// Per-repo turn snapshot for the Stop "review queue GREW this turn" nag. SessionStart writes
// the current review count; Stop compares + rewrites it. Machine-local + disposable (the temp
// dir), keyed by a sanitized repo path so parallel projects don't collide. FAIL-OPEN: a read
// returns null (Stop then can't claim growth, so it stays silent — the safe direction); a write
// is best-effort. CLAUDE_KIT_TURN_STATE overrides the dir so the test harness can isolate it.
//
// `slot` partitions UNRELATED concerns into SEPARATE files (KIT-T021): housekeeping does a full
// overwrite (`writeTurnState(root, {review})`) at Stop, which would clobber any sibling key a
// later-running Stop hook stashed in the same object. A slot gives land-alert its own file so the
// two never race. The default slot keeps the original `<repo>.json` filename (back-compat for the
// existing review-count snapshot).
// A gate dry run (lib/gate-dry-flag.mjs) reads the state as the live hook does and writes none of it.

import { appendFileSync, readFileSync, writeFileSync, mkdirSync, lstatSync, readdirSync, rmSync } from 'node:fs';
import { join } from 'node:path';
import { tmpdir } from 'node:os';
import { isGateDryRun } from './gate-dry-flag.mjs';

// One folder per user where the temp folder is shared (no user id on Windows, whose temp folder is already the user's own).
const userSuffix = () => (typeof process.getuid === 'function' ? `-${process.getuid()}` : '');
export const stateDir = () => process.env.CLAUDE_KIT_TURN_STATE || join(tmpdir(), `claude-kit-turnstate${userSuffix()}`);
// The state holds session ids and file names: private to the user.
export const DIR_MODE = 0o700;
export const FILE_MODE = 0o600;
const repoKey = (root) => String(root).replace(/[:\\/ ]/g, '-').replace(/^-+/, '') || 'root';

// The state directory, only when it is a real directory (never a link) its user owns; null otherwise, and nothing is read from
// or written to it. A shared temp folder lets another user pre-make the name. Where there is no user id the owner is not tested.
export function privateStateDir(create) {
  const dir = stateDir();
  try {
    if (create) mkdirSync(dir, { recursive: true, mode: DIR_MODE });
    const entry = lstatSync(dir);
    const mine = typeof process.getuid !== 'function' || entry.uid === process.getuid();
    return entry.isDirectory() && mine ? dir : null;
  } catch {
    return null;
  }
}

const inDir = (dir, name) => (dir ? join(dir, name) : null);
const statePathIn = (dir, root, slot) => inDir(dir, slot ? `${repoKey(root)}.${slot}.json` : `${repoKey(root)}.json`);

// A RECORD slot is an append-only JSON-lines file: concurrent writers each add a line and none rewrites another's, which a
// read-modify-write state file cannot promise (KIT-T1133). Used where several writers of one session record at once.
const recordsPathIn = (dir, root, slot) => inDir(dir, `${repoKey(root)}.${slot}.jsonl`);

export function appendTurnRecord(root, slot, record) {
  if (isGateDryRun()) return;
  try {
    const p = recordsPathIn(privateStateDir(true), root, slot);
    if (p) appendFileSync(p, `${JSON.stringify(record)}\n`, { mode: FILE_MODE });
  } catch {
    /* turn state is best-effort — never break a hook */
  }
}

/** The records of a RECORD slot, oldest first; a torn or unreadable line is skipped. */
export function readTurnRecords(root, slot) {
  let text = '';
  try { text = readFileSync(recordsPathIn(privateStateDir(false), root, slot), 'utf8'); } catch { return []; }
  return text.split('\n').filter(Boolean).flatMap((line) => {
    try { return [JSON.parse(line)]; } catch { return []; }
  });
}

/** Every slot name of `root` starting with `prefix`, state files and record files alike. */
export function turnSlotNames(root, prefix) {
  const head = `${repoKey(root)}.${prefix}`;
  try {
    const names = readdirSync(privateStateDir(false)).filter((f) => f.startsWith(head)).map((f) => f.slice(repoKey(root).length + 1).replace(/\.jsonl?$/, ''));
    return [...new Set(names)];
  } catch {
    return [];
  }
}

/** Every slot of `root` whose name starts with `prefix`, as Map(slot -> state). Empty when none. */
export function readTurnSlots(root, prefix) {
  const head = `${repoKey(root)}.${prefix}`;
  const slots = new Map();
  try {
    for (const f of readdirSync(privateStateDir(false))) {
      if (!f.startsWith(head) || !f.endsWith('.json')) continue;
      const slot = f.slice(repoKey(root).length + 1, -'.json'.length);
      const state = readTurnState(root, slot);
      if (state) slots.set(slot, state);
    }
  } catch { /* no state dir yet, or one that is not the user's own */ }
  return slots;
}

export function readTurnState(root, slot = '') {
  try {
    return JSON.parse(readFileSync(statePathIn(privateStateDir(false), root, slot), 'utf8'));
  } catch {
    return null;
  }
}

export function clearTurnState(root, slot = '') {
  if (isGateDryRun()) return;
  try {
    const p = statePathIn(privateStateDir(false), root, slot);
    if (p) rmSync(p, { force: true });
  } catch {
    /* already gone */
  }
}

export function writeTurnState(root, state, slot = '') {
  if (isGateDryRun()) return;
  try {
    const p = statePathIn(privateStateDir(true), root, slot);
    if (p) writeFileSync(p, JSON.stringify(state) + '\n', { mode: FILE_MODE });
  } catch {
    /* turn state is best-effort — never break a hook */
  }
}
