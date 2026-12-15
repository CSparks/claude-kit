// What the Codex sessions of this machine logged lately, read from their rollouts (KIT-T735). A rollout is one JSON row a
// line under <CODEX_HOME>/sessions/<year>/<month>/<day>/; its first row names the session's working directory.
//
//   codexSessions(sinceMs, env) -> [{ cwd, changes: [{ path, type, content, diff, moved, at }], open }] for each session
//     that logged a row at or after sinceMs. `changes` are the completed patches of the tail of the rollout, oldest first;
//     `open` is true when a tool call there has no result yet.
//
// A rollout's file times do not follow its appends, so the last row's own timestamp says whether a session is live. A
// rollout is read again only when its size changed. Every unreadable file or row is skipped: a record not read excuses
// nothing.

import { closeSync, openSync, readSync, readdirSync, statSync } from 'node:fs';
import { homedir } from 'node:os';
import { join } from 'node:path';

const DAY_FOLDERS_READ = 7;
const HEAD_BYTES = 1 << 16;
const PROBE_BYTES = 1 << 16;
const TAIL_BYTES = 1 << 23;
const ROW_STAMP = /^\{"timestamp":"([^"]+)"/gm;
const CWD = /"cwd":("(?:[^"\\]|\\.)*")/;
const PATCH_MARK = '"FileChange"';
const CALL_MARK = '_call';
const CALL_TYPES = /^(?:custom_tool_call|function_call)$/;
const RESULT_TYPES = /^(?:custom_tool_call|function_call)_output$/;

const cache = new Map();

export const codexHome = (env = process.env) => env.CODEX_HOME || join(homedir(), '.codex');

const names = (dir) => {
  try { return readdirSync(dir).sort().reverse(); } catch { return []; }
};

function rolloutFiles(env) {
  const root = join(codexHome(env), 'sessions');
  const days = names(root).flatMap((year) => names(join(root, year))
    .flatMap((month) => names(join(root, year, month)).map((day) => join(root, year, month, day))));
  return days.slice(0, DAY_FOLDERS_READ).flatMap((dir) => names(dir).filter((f) => f.endsWith('.jsonl')).map((f) => join(dir, f)));
}

const slice = (fd, from, length) => {
  const buffer = Buffer.alloc(length);
  return buffer.toString('utf8', 0, readSync(fd, buffer, 0, length, from));
};

const tail = (fd, size, bytes) => slice(fd, Math.max(0, size - bytes), Math.min(size, bytes));

// The time of the last row; a last row longer than the probe shows no stamp and counts as now.
function lastRowAt(fd, size) {
  const stamps = [...tail(fd, size, PROBE_BYTES).matchAll(ROW_STAMP)];
  return stamps.length ? Date.parse(stamps.at(-1)[1]) : Date.now();
}

const parsed = (line) => {
  try { return JSON.parse(line); } catch { return null; }
};

function patchesOf(row) {
  const item = row.payload && row.payload.item;
  if (!item || item.type !== 'FileChange' || item.status !== 'completed') return [];
  const at = Date.parse(row.timestamp);
  return Object.entries(item.changes || {}).map(([path, change]) => ({
    path, type: change.type, content: change.content, diff: change.unified_diff, moved: Boolean(change.move_path), at,
  }));
}

function readSession(fd, size) {
  const [, cwd] = CWD.exec(slice(fd, 0, Math.min(size, HEAD_BYTES))) || [];
  const changes = [];
  const calls = new Set();
  for (const line of tail(fd, size, TAIL_BYTES).split('\n')) {
    if (!line.includes(PATCH_MARK) && !line.includes(CALL_MARK)) continue;
    const row = parsed(line);
    if (!row || !row.payload) continue;
    const { type, call_id: id } = row.payload;
    if (CALL_TYPES.test(type)) calls.add(id);
    else if (RESULT_TYPES.test(type)) calls.delete(id);
    else changes.push(...patchesOf(row));
  }
  return { cwd: cwd ? JSON.parse(cwd) : '', changes, open: calls.size > 0 };
}

const withFile = (file, read) => {
  const fd = openSync(file, 'r');
  try { return read(fd); } finally { closeSync(fd); }
};

// What was last read of a rollout, kept while its size stands; the tail is read only once a live session is asked for.
function heldOf(file) {
  const { size } = statSync(file);
  let held = cache.get(file);
  if (!held || held.size !== size) {
    held = { size, lastAt: withFile(file, (fd) => lastRowAt(fd, size)) };
    cache.set(file, held);
  }
  return held;
}

function sessionOf(file, sinceMs) {
  try {
    const held = heldOf(file);
    if (held.lastAt < sinceMs) return null;
    held.session ??= withFile(file, (fd) => readSession(fd, held.size));
    return held.session;
  } catch {
    return null;
  }
}

export const codexSessions = (sinceMs, env = process.env) => rolloutFiles(env).map((f) => sessionOf(f, sinceMs)).filter(Boolean);
