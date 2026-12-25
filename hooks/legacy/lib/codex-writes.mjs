// Is a changed source file wholly the work of Codex patches logged during a shell call? (hand-write-detect, KIT-T735)
//   codexAccounts(root, rel, { sinceMs, signature, head }) -> true when undoing those patches, newest first, gives the file as
//     it was before the call. `signature` is its pre-call snapshot entry (undefined: it was clean, so `head`'s blob).
//   codexBusy(root, sinceMs) -> true when a Codex session working in `root` has a tool call open (its patch is not logged yet)
// The proof is by content alone: the call's command is not read, and a change the call also made leaves a difference.

import { createHash } from 'node:crypto';
import { execFileSync } from 'node:child_process';
import { readFileSync, realpathSync, statSync } from 'node:fs';
import { basename, isAbsolute, join, relative } from 'node:path';
import { codexSessions } from './codex-rollouts.mjs';
import { GONE } from '../../lib/shell-snapshot.mjs';

// The wait for a record stays inside the hook's own time limit (hook-limits.mjs).
export const CODEX_SETTLE_MAX_MS = 8000;
export const CODEX_POLL_MS = 500;
const OPEN_CALL_LEAD_MS = 60000;
const BLOB_MAX_BYTES = 1 << 20;
const SIGNATURE_HASH = /^\d+:([0-9a-f]{40})$/;
const HUNK = /^@@ -\d+(?:,(\d+))? \+(\d+)(?:,(\d+))? @@/;
const OUTSIDE = /^\.\.(?:[\\/]|$)/;

const toLf = (text) => text.replace(/\r\n/g, '\n');
const bare = (text) => toLf(text).replace(/\n$/, '');
const sha1 = (text) => createHash('sha1').update(text).digest('hex');

const real = (path) => {
  try { return realpathSync.native(path); } catch { return ''; }
};

const sameFile = (a, b) => basename(a).toLowerCase() === basename(b).toLowerCase() && real(a) !== '' && relative(real(a), real(b)) === '';

// The file as it was before the call: absent, its committed text, or the hash the snapshot took; null when unknown.
function stateBefore(root, rel, signature, head) {
  if (signature === GONE) return { absent: true };
  if (signature !== undefined) {
    const [, hash] = SIGNATURE_HASH.exec(signature) || [];
    return hash ? { hash } : null;
  }
  try {
    const blob = execFileSync('git', ['-C', root, 'cat-file', 'blob', `${head}:${rel}`], { maxBuffer: BLOB_MAX_BYTES, stdio: ['ignore', 'pipe', 'ignore'] });
    return { text: blob.toString('utf8') };
  } catch {
    return { absent: true };
  }
}

// Git and the patch tool may each end lines and files differently, so every ending of the same lines is the same file.
function matches(text, state) {
  if (state.absent) return false;
  if (state.text !== undefined) return bare(text) === bare(state.text);
  return [text, bare(text), `${bare(text)}\n`].some((t) => sha1(t) === state.hash || sha1(t.replace(/\n/g, '\r\n')) === state.hash);
}

// The hunks of a unified diff, each with the lines it replaced and the lines it made; [] when a line precedes a header.
function hunksOf(diff) {
  const hunks = [];
  for (const line of toLf(diff).replace(/\n$/, '').split('\n')) {
    const header = HUNK.exec(line);
    if (header) {
      const [, oldCount = 1, start, newCount = 1] = header;
      hunks.push({ oldCount: Number(oldCount), start: Number(start), newCount: Number(newCount), old: [], made: [] });
      continue;
    }
    if (line.startsWith('\\')) continue;
    const hunk = hunks.at(-1);
    if (!hunk) return [];
    if (line[0] !== '+') hunk.old.push(line.slice(1));
    if (line[0] !== '-') hunk.made.push(line.slice(1));
  }
  return hunks;
}

// The text before the patch, or null when the patched lines are not where the patch left them.
function undo(text, diff) {
  const hunks = typeof diff === 'string' ? hunksOf(diff) : [];
  if (!hunks.length) return null;
  const lines = text.split('\n');
  for (const { oldCount, start, newCount, old, made } of hunks.reverse()) {
    const at = newCount === 0 ? start : start - 1;
    if (old.length !== oldCount || made.length !== newCount || made.some((line, i) => lines[at + i] !== line)) return null;
    lines.splice(at, newCount, ...old);
  }
  return lines.join('\n');
}

function accounted(current, changes, state) {
  let text = current;
  for (const change of changes) {
    if (change.moved) return false;
    if (change.type === 'add') return Boolean(state.absent) && bare(change.content ?? '') === bare(text);
    text = undo(text, change.diff);
    if (text === null) return false;
    if (matches(text, state)) return true;
  }
  return false;
}

export function codexAccounts(root, rel, { sinceMs, signature, head }) {
  try {
    const file = join(root, rel);
    // Newest first: each session logs oldest first, so reversing before the stable sort orders patches of one instant.
    const changes = codexSessions(sinceMs).flatMap((s) => s.changes)
      .filter((c) => c.at >= sinceMs && sameFile(c.path, file))
      .reverse()
      .sort((a, b) => b.at - a.at);
    if (!changes.length || statSync(file).size > BLOB_MAX_BYTES) return false;
    const state = stateBefore(root, rel, signature, head);
    return Boolean(state) && accounted(toLf(readFileSync(file, 'utf8')), changes, state);
  } catch {
    return false;
  }
}

const worksIn = (cwd, root) => {
  if (real(cwd) === '') return false;
  const inside = relative(real(root), real(cwd));
  return !OUTSIDE.test(inside) && !isAbsolute(inside);
};

export const codexBusy = (root, sinceMs) => codexSessions(sinceMs - OPEN_CALL_LEAD_MS).some((s) => s.open && worksIn(s.cwd, root));
