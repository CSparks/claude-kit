// The effect of one shell call on a repo's working tree (KIT-D117): every dirty path with its mtime and size (and a content hash for source),
// taken before the call and compared after it. Nothing is parsed to find a write, so every sink and path
// form is seen alike.
//   snapshotDirty(root) -> { [relPath]: signature }          capped at ENTRIES_MAX paths; throws when `git status` fails (an
//     empty snapshot of a tree git could not read would name nothing, KIT-T1271)
//   headOf(root) -> the commit HEAD names, '' outside a repo
//   changedSince(root, before, headBefore) -> paths the call created, modified, deleted or reverted; a path a
//     HEAD move since headBefore committed (a broker landing) and that is clean now is the landing's, not the call's
//   (`after` and `captured`: the tree and ignore state now, taken once for several comparisons)
//   handWrittenSources(root, before, command, headBefore, { shell, ignoreBefore, canWrite, after, captured }) -> created or changed hand-authored source paths
//     still on disk, none of it build output (build-output.mjs: a build-tree marker counts only when `before` held it and the call
//     left it alone; an ignore rule the call added or changed exempts nothing, ignore-state.mjs lists what it hid); a deleted path
//     is no write (nothing is left to re-save), and [] when the command cannot write a source
//     file (inert-command.mjs: generators, build and test runners, kit verbs, readers): a change that landed meanwhile
//     (another agent's edit, a broker landing) is another writer's; `canWrite` skips that test for a call already known to be
//     no such command (a snapshot is only ever taken of one)

import { createHash } from 'node:crypto';
import { readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { git, gitTry } from './exec.mjs';
import { isSourcePath } from './shell-source-write.mjs';
import { isInertCommand } from './inert-command.mjs';
import { buildOutputJudge } from './build-output.mjs';
import { newIgnoredSources } from './ignore-state.mjs';

const ENTRIES_MAX = 5000;
const MIN_ENTRY_LENGTH = 4;
/** The signature of a path that is not on disk. */
export const GONE = 'gone';

const HASH_MAX_BYTES = 1 << 20;

// Source files carry a content hash beside mtime and size: a same-size rewrite inside one coarse timestamp tick
// leaves the other two unchanged (KIT-T710).
const contentHash = (path, size) => {
  try { return size <= HASH_MAX_BYTES ? createHash('sha1').update(readFileSync(path)).digest('hex') : ''; } catch { return ''; }
};

/** The content hash of `rel` as it sits on disk now, '' when it is missing or too large to hash. */
export const contentHashOf = (root, rel) => {
  try {
    const path = join(root, rel);
    return contentHash(path, statSync(path).size);
  } catch {
    return '';
  }
};

// A source file is its size and content hash, so a touch or a rewrite that leaves the bytes alone (a `git stash` and pop, a
// checkout of the same text) is no change; any other file, or one too large to hash, is its mtime and size too (KIT-T1255).
const signature = (root, rel) => {
  try {
    const path = join(root, rel);
    const s = statSync(path);
    const hash = isSourcePath(rel) ? contentHash(path, s.size) : '';
    return hash ? `${s.size}:${hash}` : `${s.mtimeMs}:${s.size}`;
  } catch {
    return GONE;
  }
};

export function snapshotDirty(root) {
  const snap = {};
  const status = gitTry(['status', '--porcelain=v1', '-z', '--untracked-files=all'], root);
  if (!status.ok) throw new Error(`git status failed in ${root}: ${String(status.out).trim().slice(0, 200)}`);
  const parts = status.out.split('\0');
  let count = 0;
  for (let i = 0; i < parts.length && count < ENTRIES_MAX; i++) {
    const entry = parts[i];
    if (entry.length < MIN_ENTRY_LENGTH) continue;
    if (/[RC]/.test(entry.slice(0, 2))) i++;
    const rel = entry.slice(3);
    snap[rel] = signature(root, rel);
    count++;
  }
  return snap;
}

export const headOf = (root) => git(['rev-parse', '--verify', '-q', 'HEAD'], root).trim();

const landedSince = (root, headBefore) => {
  const now = headOf(root);
  if (!headBefore || !now || now === headBefore) return new Set();
  return new Set(git(['diff', '--name-only', '-z', headBefore, now], root).split('\0').filter(Boolean));
};

export function changedSince(root, before, headBefore = '', after = snapshotDirty(root)) {
  const landed = landedSince(root, headBefore);
  const rels = new Set([...Object.keys(after), ...Object.keys(before)]);
  return [...rels].filter((rel) => !(landed.has(rel) && !(rel in after))
    && (after[rel] ?? signature(root, rel)) !== (before[rel] ?? null));
}

export function handWrittenSources(root, before, command, headBefore = '', { shell = '', ignoreBefore = null, canWrite = false, after, captured = null } = {}) {
  if (!canWrite && isInertCommand(command, { root, shell })) return [];
  const changed = changedSince(root, before, headBefore, after);
  const changedSet = new Set(changed);
  const outputOf = buildOutputJudge(root, { markerStands: (marker) => marker in before && !changedSet.has(marker), ignoredStands: false });
  return [...new Set([...changed, ...newIgnoredSources(root, ignoreBefore, captured)])]
    .filter((rel) => isSourcePath(rel) && signature(root, rel) !== GONE && !outputOf(rel));
}
