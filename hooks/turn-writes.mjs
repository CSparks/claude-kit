// The turn's WRITES LEDGER (KIT-T106) — which repo-relative paths this turn's Write/Edit
// calls touched. pre-write records; commit-gate reads, so a bare `git commit` can name the
// staged paths the turn did NOT author.
//
// Machine-local turn state, never a durable record: entries are timestamped so a reader can
// bound them to the current turn, the list is capped, and every path fails open — a lost
// entry costs at most a missing warning.

import { existsSync } from 'node:fs';
import { basename, dirname } from 'node:path';
import { git, readTurnState, writeTurnState } from './lib.mjs';
import { appendTurnRecord, readTurnRecords, turnSlotNames } from './lib/turn-state.mjs';
import { clearHandWrite } from './lib/hand-writes.mjs';
import { movedWrite } from './lib/tool-writes.mjs';
import { superprojectOf } from './lib/paths.mjs';

export const TURN_WRITES_SLOT = 'writes';
const TURN_WRITES_MAX = 300;

// Repo-relative, POSIX, no leading './' — the shape `git diff --cached --name-only` prints.
// '' when the file is not inside a git repo.
//
// git answers this, not string arithmetic: the payload's path and the git root can be two
// spellings of the same directory (a Windows 8.3 short name, a symlinked temp dir), which a
// prefix test gets wrong. `rev-parse --show-prefix` is asked in the file's nearest EXISTING
// directory, so it also works for a file the Write is about to create inside new folders.
export function repoRelative(root, file) {
  const raw = String(file || '');
  if (!raw) return '';
  let dir = dirname(raw);
  const unborn = [basename(raw)];
  while (!existsSync(dir) && dirname(dir) !== dir) {
    unborn.unshift(basename(dir));
    dir = dirname(dir);
  }
  const prefix = git(['rev-parse', '--show-prefix'], dir).trim();
  if (prefix === '' && !git(['rev-parse', '--is-inside-work-tree'], dir).trim()) return '';
  return `${prefix}${unborn.join('/')}`;
}

const SESSION_RECORDS_MAX = 20000;
const sessionSlot = (sid) => `swrites-${String(sid).replace(/[^A-Za-z0-9_-]/g, '_')}`;

// Returns the repo-relative path it recorded, '' when the file is in no repo.
export function recordTurnWrite(root, file, sessionId = '') {
  const rel = repoRelative(root, file);
  if (!rel) return '';
  if (sessionId) { recordSessionWrite(root, rel, sessionId); clearHandWrite(root, sessionId, rel); }
  const prev = readTurnState(root, TURN_WRITES_SLOT) || {};
  const files = Array.isArray(prev.files) ? prev.files : [];
  files.push({ p: rel, ts: Date.now() });
  writeTurnState(root, { files: files.slice(-TURN_WRITES_MAX) }, TURN_WRITES_SLOT);
  return rel;
}

// Paths written at/after `sinceMs` (0 = every recorded path), as a Set of repo-relative paths.
export function turnWrites(root, sinceMs = 0) {
  const state = readTurnState(root, TURN_WRITES_SLOT) || {};
  const files = Array.isArray(state.files) ? state.files : [];
  return new Set(files.filter((f) => f && f.p && (f.ts || 0) >= sinceMs).map((f) => f.p));
}

// When the current turn started: the UserPromptSubmit capture snapshot's timestamp, or 0 when
// unavailable — then the whole ledger counts, the lenient direction (fewer false warnings).
export function turnStartMs(root) {
  const snap = readTurnState(root, 'request-capture') || {};
  return Number(snap.ts) || 0;
}

// SESSION ledger (KIT-T407): every repo-relative path this SESSION's Write/Edit calls touched,
// kept per session id so a second session in the same checkout is never mistaken for this one. One appended record per
// write, so the several writers of a session recording at once never drop each other's paths (KIT-T1133); a state
// file an older hook version wrote is read alongside.
function recordSessionWrite(root, rel, sessionId) {
  const head = git(['rev-parse', 'HEAD'], root).trim();
  appendTurnRecord(root, sessionSlot(sessionId), head ? { p: rel, h: head } : { p: rel });
}

// The paths of a session slot and the HEAD each was last written at.
function sessionLedger(root, slot) {
  const legacy = readTurnState(root, slot) || {};
  const files = new Set(Array.isArray(legacy.files) ? legacy.files : []);
  const heads = { ...(legacy.heads || {}) };
  for (const record of readTurnRecords(root, slot).slice(-SESSION_RECORDS_MAX)) {
    if (!record || !record.p) continue;
    files.add(record.p);
    if (record.h) heads[record.p] = record.h;
  }
  return { files, heads };
}

// Activity inside a submodule (a Write/Edit there, or a commit made in it) counts as this session
// authoring that submodule's gitlink in the superproject, so pinning it is not a foreign path.
// No-op when `subRoot` is not a submodule; fails open on any error.
export function recordSubmoduleActivity(subRoot, sessionId) {
  if (!sessionId || !subRoot) return;
  const superRoot = superprojectOf(subRoot);
  if (!superRoot) return;
  const rel = repoRelative(superRoot, subRoot);
  if (rel) recordSessionWrite(superRoot, rel, sessionId);
}

// The HEAD commit at this session's latest write of each path, by repo-relative path; a path recorded before heads
// were kept, or in a repo with no commit, has none.
export function sessionWriteHeads(root, sessionId) {
  return sessionId ? sessionLedger(root, sessionSlot(sessionId)).heads : {};
}

export function sessionWrites(root, sessionId) {
  return sessionId ? sessionLedger(root, sessionSlot(sessionId)).files : new Set();
}

// Workflow-store paths are written by cap/t through Bash, so no Write hook sees them.
const isStorePath = (p) => p.startsWith('.ai/') || p.includes('/.ai/');

// Source paths in `paths` this session never wrote. [] when the session has no ledger (a
// resumed or unidentified session cannot be judged — fail open).
export function foreignPaths(root, paths, sessionId) {
  const mine = sessionWrites(root, sessionId);
  if (!mine.size) return [];
  return paths.filter((p) => !isStorePath(p) && !mine.has(p) && !movedWrite(root, p, sessionId) && !lockOfOwnCrate(p, mine));
}

// A Cargo.lock cargo regenerated for a crate this session wrote (a Cargo.toml beside it or beneath its directory): the
// shell call that ran cargo may sit in another repo's cwd, so no shell hook credited the lock to the session (KIT-T1250).
const LOCK_FILE = 'Cargo.lock';
const MANIFEST_FILE = 'Cargo.toml';
function lockOfOwnCrate(path, mine) {
  if (path !== LOCK_FILE && !path.endsWith(`/${LOCK_FILE}`)) return false;
  const dir = path.slice(0, path.length - LOCK_FILE.length);
  return [...mine].some((p) => p.startsWith(dir) && (p === `${dir}${MANIFEST_FILE}` || p.endsWith(`/${MANIFEST_FILE}`)));
}

// Record a path a non-Write tool changed (a Bash/PowerShell/node script) as this session's own.
export function recordSessionPath(root, rel, sessionId) {
  if (sessionId && rel) recordSessionWrite(root, rel, sessionId);
}

const SESSION_SLOT_PREFIX = 'swrites-';

/**
 * Sessions whose write ledger holds any of `paths` (repo-relative, POSIX), most paths first:
 * [{ session, count }]. Names who probably edited the files now sitting dirty in `root`.
 */
export function sessionsWriting(root, paths) {
  const wanted = new Set(paths);
  const found = [];
  for (const slot of turnSlotNames(root, SESSION_SLOT_PREFIX)) {
    const count = [...sessionLedger(root, slot).files].filter((f) => wanted.has(f)).length;
    if (count) found.push({ session: slot.slice(SESSION_SLOT_PREFIX.length), count });
  }
  return found.sort((a, b) => b.count - a.count);
}
