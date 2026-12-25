#!/usr/bin/env node
// code-index-sweep.mjs — the upkeep of the index folder (KIT-T2308): removes the index of a folder
// that is gone or temporary and the side files an interrupted delete left, and gives a live index's
// spare space back. The resident q server starts it from a published runtime only: the side files at
// every start, the rest detached at most once a day.
//
//   node code-index-sweep.mjs [--dir <cache>]           dry run: every index with size, last use and reason
//   node code-index-sweep.mjs --names-only              the same from file names alone, opening no index
//   node code-index-sweep.mjs --run [--dir <cache>]     delete and compact
//
// Only `<key>.db` files holding the index's own tables, and SQLite side files, are deleted. A project
// not searched for a while is listed, never removed.

import { spawn } from 'node:child_process';
import { readdirSync, readFileSync, statSync, unlinkSync, utimesSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { resolveEngine } from './db-engine.mjs';
import { isTemporaryRoot, pathStatus, resolveKey, ROOT_KEY, temporaryDirs } from './code-index-roots.mjs';
import { isMain } from './is-main.mjs';
import { cacheDir } from './q-server-proto.mjs';
import { isSealedRuntime } from './runtime-path.mjs';

const SELF = fileURLToPath(import.meta.url);
const SIDE = ['-journal', '-wal', '-shm'];
const SIDE_FILE = /^(.*\.db)-(?:journal|wal|shm)$/;
const OWN_TABLES = ['files', 'content', 'symbols', 'meta'];
const STAMP_FILE = 'sweep.stamp';
const DAY_MS = 24 * 60 * 60 * 1000;
const IDLE_DAYS = 14;
const COMPACT_EVERY_MS = 7 * DAY_MS;
const COMPACT_MIN_BYTES = 16 * 1024 * 1024;
const COMPACT_FREE_SHARE = 0.25;
const MERGE_PAGES = 500;
const BUSY_MS = 2000;
const COMPACTED_KEY = 'compacted';
const NOT_OURS = 'not an index, or unreadable';
const INTERRUPTED = 'left by an interrupted delete';

const statOf = (path) => { try { return statSync(path); } catch { return null; } };
const sizeOf = (path) => statOf(path)?.size || 0;
const bytesOf = (path) => [path, ...SIDE.map((s) => path + s)].reduce((n, p) => n + sizeOf(p), 0);
// Every search marks its index (code-index.mjs markUsed); an older one shows its last write.
const usedAt = (path) => statOf(path)?.mtimeMs || 0;
const listDir = (dir) => { try { return readdirSync(dir); } catch { return []; } };
const orphans = (names) => {
  const all = new Set(names);
  return names.filter((n) => SIDE_FILE.test(n) && !all.has(SIDE_FILE.exec(n)[1]));
};

// { root } of an index this kit made, or null for any other or unreadable file.
function ownIndex(open, path, readOnly) {
  let db;
  try {
    db = open(path, { readOnly, busyTimeoutMs: BUSY_MS });
    const tables = new Set(db.all("SELECT name FROM sqlite_master WHERE type = 'table'").map((r) => r.name));
    if (!OWN_TABLES.every((t) => tables.has(t))) return null;
    return { root: db.all('SELECT value FROM meta WHERE key = ?', [ROOT_KEY])[0]?.value || null };
  } catch {
    return null;
  } finally {
    try { db?.close(); } catch { /* never opened */ }
  }
}

function verdict(key, own, temps, listed) {
  if (!own) return { remove: false, why: NOT_OURS };
  const at = own.root ? pathStatus(own.root) : resolveKey(key, listed);
  if (at.status === 'gone') return { remove: true, why: 'folder gone' };
  if (at.status === 'unknown') return { remove: false, why: 'folder unreachable' };
  if (isTemporaryRoot(at.path, temps)) return { remove: true, why: 'temporary folder' };
  return { remove: false, why: 'live' };
}

/**
 * One row per index of `dir` (its side files counted in) and per side file without one:
 * { name, path, bytes, used, remove, why }. Changes nothing, unless `repair` lets SQLite finish a broken
 * write. `namesOnly` opens no index and judges every `.db` by the folder its name spells.
 */
export async function planSweep(dir = cacheDir(), { temps = temporaryDirs(), repair = false, namesOnly = false } = {}) {
  const open = namesOnly ? null : await resolveEngine();
  if (!open && !namesOnly) return [];
  const names = listDir(dir);
  const listed = new Map();
  const indexes = names.filter((n) => n.endsWith('.db')).map((name) => {
    const path = join(dir, name);
    const facts = { name, path, bytes: bytesOf(path), used: usedAt(path) };
    const own = namesOnly ? { root: null } : ownIndex(open, path, true) || (repair ? ownIndex(open, path, false) : null);
    return { ...facts, ...verdict(name.slice(0, -'.db'.length), own, temps, listed) };
  });
  const stray = orphans(names).map((name) => {
    const path = join(dir, name);
    return { name, path, bytes: sizeOf(path), used: usedAt(path), remove: true, why: INTERRUPTED };
  });
  return [...indexes, ...stray];
}

// The index goes first: one another process holds open stays whole.
function remove(path) {
  try { unlinkSync(path); } catch { return false; }
  for (const side of SIDE) { try { unlinkSync(path + side); } catch { /* none */ } }
  return true;
}

/** Delete the side files whose index is gone: no process can own one. */
export function removeOrphans(dir) {
  return orphans(listDir(dir)).filter((n) => remove(join(dir, n)));
}

const pragma = (db, name) => Object.values(db.all(`PRAGMA ${name}`)[0])[0];
const changes = (db) => db.all('SELECT total_changes() AS n')[0].n;

// Short transactions, so a search with a changed file to write gets in between them.
function mergeText(db) {
  const merge = (pages) => db.run("INSERT INTO content(content, rank) VALUES('merge', ?)", [pages]);
  merge(-MERGE_PAGES);
  let before;
  do { before = changes(db); merge(MERGE_PAGES); } while (changes(db) - before > 1);
}

/**
 * Merge one index's text segments and hand its spare pages back, when due: weekly, or once a quarter of
 * it is spare. Under a write-ahead log searches keep reading throughout; an index that cannot switch to
 * one, or is held, is left for next time. The last-use time is kept.
 * Returns { before, after } bytes, or null when nothing was done.
 */
export async function compact(path, { now = Date.now(), minBytes = COMPACT_MIN_BYTES } = {}) {
  const open = await resolveEngine();
  if (!open || sizeOf(path) < minBytes) return null;
  const before = bytesOf(path);
  const used = new Date(usedAt(path));
  let db;
  try {
    db = open(path, { busyTimeoutMs: BUSY_MS });
    const last = Number(db.all('SELECT value FROM meta WHERE key = ?', [COMPACTED_KEY])[0]?.value || 0);
    const spare = () => pragma(db, 'freelist_count') / pragma(db, 'page_count');
    if (spare() < COMPACT_FREE_SHARE && now - last < COMPACT_EVERY_MS) return null;
    if (pragma(db, 'journal_mode = WAL') !== 'wal') return null;
    mergeText(db);
    db.run('INSERT OR REPLACE INTO meta (key, value) VALUES (?, ?)', [COMPACTED_KEY, String(now)]);
    if (spare() >= COMPACT_FREE_SHARE) db.exec('VACUUM');
    db.all('PRAGMA wal_checkpoint(TRUNCATE)');
  } catch {
    return null;
  } finally {
    try { db?.close(); } catch { /* never opened */ }
    try { utimesSync(path, used, used); } catch { /* gone */ }
  }
  return { before, after: bytesOf(path) };
}

/** Delete what planSweep marks, then compact what stays. */
export async function runSweep(dir = cacheDir(), { temps, minBytes } = {}) {
  const rows = await planSweep(dir, { temps, repair: true });
  const removed = rows.filter((r) => r.remove && remove(r.path));
  const compacted = [];
  for (const r of rows.filter((x) => !x.remove && x.why !== NOT_OURS)) {
    const done = await compact(r.path, { minBytes });
    if (done) compacted.push({ name: r.name, ...done });
  }
  return { removed, compacted };
}

const launch = () => spawn(process.execPath, [SELF, '--run'], { detached: true, stdio: 'ignore', windowsHide: true }).unref();

/** At a server start: clear side files without an index, and start a detached sweep when the last is a day old. */
export function maybeSweep({ dir = cacheDir(), env = process.env, start = launch, now = Date.now(), sealed = isSealedRuntime(dirname(SELF)) } = {}) {
  if (!sealed || env.CLAUDE_KIT_CODE_INDEX_DIR) return false;
  removeOrphans(dir);
  const stamp = join(dir, STAMP_FILE);
  try {
    if (now - Number(readFileSync(stamp, 'utf8')) < DAY_MS) return false;
  } catch { /* never swept */ }
  try {
    writeFileSync(stamp, String(now));
    start();
  } catch {
    return false;
  }
  return true;
}

const MB = 1024 * 1024;
const mb = (n) => `${(n / MB).toFixed(1)} MB`;
const total = (rows) => rows.reduce((n, r) => n + r.bytes, 0);
const day = (ms) => new Date(ms).toISOString().slice(0, 10);
const count = (label, rows) => `${label}: ${rows.length} file(s), ${mb(total(rows))}`;

/** The dry-run text: every row, removals first and largest first, then totals. */
export function report(rows, { now = Date.now() } = {}) {
  const ordered = [...rows].sort((a, b) => Number(b.remove) - Number(a.remove) || b.bytes - a.bytes);
  const gone = ordered.filter((r) => r.remove);
  const idle = ordered.filter((r) => !r.remove && now - r.used >= IDLE_DAYS * DAY_MS);
  return [
    'action      size  last use    reason  file',
    ...ordered.map((r) => `${r.remove ? 'remove' : 'keep  '}  ${mb(r.bytes).padStart(10)}  ${day(r.used)}  ${r.why}  ${r.name}`),
    ...[...new Set(gone.map((r) => r.why))].map((why) => count(why, gone.filter((r) => r.why === why))),
    count('would remove', gone),
    count('would keep', ordered.filter((r) => !r.remove)),
    count(`of those kept, not used for ${IDLE_DAYS} days or more (listed only)`, idle),
  ];
}

async function main(argv) {
  const at = argv.indexOf('--dir');
  const dir = at >= 0 ? argv[at + 1] : cacheDir();
  if (argv.includes('--run')) await runSweep(dir);
  else console.log(report(await planSweep(dir, { namesOnly: argv.includes('--names-only') })).join('\n'));
}

if (isMain(import.meta.url)) await main(process.argv.slice(2));
