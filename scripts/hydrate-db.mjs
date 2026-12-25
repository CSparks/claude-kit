#!/usr/bin/env node
// hydrate-db.mjs — build the DERIVED SQLite query cache from the .ai markdown stores
// (KIT-T004). The markdown is the single source of truth; this DB is disposable,
// gitignored, and ONE-WAY hydrated. Nothing ever writes it back to markdown.
//
//   node scripts/hydrate-db.mjs                  # hydrate ALL scopes -> <kit-root>/.cache/workflow.db
//   node scripts/hydrate-db.mjs --root <dir>     # hydrate ONE .ai root only (single-scope)
//   node scripts/hydrate-db.mjs --db <path>      # write the db somewhere else
//   node scripts/hydrate-db.mjs --if-stale       # skip if no store file is newer than db
//   node scripts/hydrate-db.mjs --root <dir> --allow-unregistered   # repair: force an unadopted root in
//
// SHARED-CACHE GUARD (KIT-T164): a `--root` hydrate into the DEFAULT db is refused unless that
// root is a REGISTERED project (see isRegisteredStore). A store names its own scope, and a
// single-root hydrate replaces that scope wholesale — so an unadopted directory claiming a live
// key could erase it. Naming your own `--db` is unrestricted; the shared cache is not.
//
// CROSS-SCOPE (KIT-T031): with no --root, the cache indexes EVERY registered project's
// stores (the registry's projects + central data, via projectAiDirs()) PLUS claude-kit's
// own .ai, unioned into the one DB. Scope still comes from each item's id prefix, so a
// query from any cwd sees all scopes. `--root <dir>` forces a single-scope hydrate.
//
// SCHEMA — borrowed in shape from the maintainer's workflow repo
// (server/prisma/schema.prisma) and ADAPTED to KIT's markdown-as-truth model:
//   * workflow's Project+Task (a row per work item, code/status/path) collapse into ONE
//     `items` table keyed by the markdown id, with scope split out (workflow used a
//     Project FK; KIT encodes scope in the id prefix).
//   * workflow's Comment.parentId threading + Task relations generalize into a single
//     `links(from,rel,to)` edge table — the relationship graph KIT-D012/T003 want.
//   * workflow's Document/Decision provenance maps to `artifacts(path,produced_by,informs)`.
//   * workflow's activity.service (which UNIONS comments/worklogs/decisions/blockers and
//     sorts by timestamp) becomes a materialized `history(item_id,ts,event,detail)` table.
//   * FTS5 replaces workflow's substring search — the agent-retrieval driver.
// DROPPED from workflow: the ORM, write-back, and DB-as-source — all edits go to markdown.

import { mkdirSync, statSync, existsSync, rmSync, readdirSync, realpathSync, readFileSync, writeFileSync } from 'node:fs';
import { join, dirname, resolve } from 'node:path';
import { tmpdir } from 'node:os';
import { fileURLToPath } from 'node:url';
import { readIdConfig } from './id-utils.mjs';
import { resolveEngine } from './db-engine.mjs';
import { planSync, planFiles, hasWork, applyPlan } from './hydrate-sync.mjs';
import { registryPath } from '../hooks/lib/registry.mjs';
import { isLockError, lockTimeoutMs } from './q-lock.mjs';
import { projectAiDirs } from '../hooks/lib.mjs';
import { isMain } from './is-main.mjs';
import { isSealedRuntime } from './runtime-path.mjs';

const KIT_ROOT = dirname(dirname(fileURLToPath(import.meta.url)));

// One database per machine, beside the project registry, whatever folder the kit runs from: a checkout's hooks and
// the published runtime's commands read the same one (KIT-T2307). kit-store::cache::db_path is the Rust twin.
export function defaultDbPath() {
  if (process.env.CLAUDE_KIT_DB) return process.env.CLAUDE_KIT_DB;
  return join(dirname(registryPath()), 'claude-kit-cache', 'workflow.db');
}

// Left beside the database when a sync fails; the service's watcher answers it with a full comparison.
export const FAILED_MARK = 'refresh-failed';
function markFailed(dbPath, why) {
  try { writeFileSync(join(dirname(dbPath), FAILED_MARK), `${why}\n`); } catch { /* the cache folder is unwritable: nothing to leave */ }
}

const SCHEMA = `
CREATE TABLE items (
  id        TEXT PRIMARY KEY,
  scope     TEXT NOT NULL,
  store     TEXT NOT NULL,
  type      TEXT,
  status    TEXT,
  priority  TEXT,
  title     TEXT,
  summary   TEXT,
  body_len  INTEGER,
  parent    TEXT,
  milestone TEXT,
  num       INTEGER,
  archived  INTEGER NOT NULL DEFAULT 0,
  file      TEXT NOT NULL,
  fts_rowid INTEGER
);
CREATE INDEX idx_items_scope    ON items(scope);
CREATE INDEX idx_items_store    ON items(store);
CREATE INDEX idx_items_status   ON items(status);
CREATE INDEX idx_items_priority ON items(priority);
CREATE INDEX idx_items_parent   ON items(parent);
CREATE INDEX idx_items_type     ON items(type);
CREATE INDEX idx_items_scope_store ON items(scope, store);
-- the incremental sync deletes a dirty/removed file's rows via WHERE file=? AND scope=? — REQUIRED
-- so that per-file delete is an index seek, not a full scan (KIT-T026 efficiency mandate).
CREATE INDEX idx_items_file        ON items(file, scope);
-- next-id MAX(num) + integrity collision/gap scans run constantly over (scope, store) ordered by num.
CREATE INDEX idx_items_scope_store_num ON items(scope, store, num);

CREATE TABLE links (
  from_id TEXT NOT NULL,
  rel     TEXT NOT NULL,
  to_id   TEXT NOT NULL
);
CREATE INDEX idx_links_from ON links(from_id);
CREATE INDEX idx_links_to   ON links(to_id);
CREATE INDEX idx_links_rel  ON links(rel);

CREATE TABLE aka (
  item_id TEXT NOT NULL,
  alias   TEXT NOT NULL
);
CREATE INDEX idx_aka_item  ON aka(item_id);
CREATE INDEX idx_aka_alias ON aka(alias);

CREATE TABLE artifacts (
  path        TEXT NOT NULL,
  produced_by TEXT,
  informs     TEXT
);
CREATE INDEX idx_artifacts_produced ON artifacts(produced_by);

CREATE TABLE history (
  item_id TEXT NOT NULL,
  ts      TEXT,
  event   TEXT,
  detail  TEXT
);
CREATE INDEX idx_history_item  ON history(item_id, ts);
CREATE INDEX idx_history_ts    ON history(ts);
CREATE INDEX idx_history_event ON history(event);

-- Standalone (non-contentless) FTS5: it stores its own copy of title+body so snippet()
-- and column reads work. A contentless table (content='') would need external rowid
-- management and can't return content — wrong fit for an agent-retrieval index.
CREATE VIRTUAL TABLE items_fts USING fts5(id UNINDEXED, title, body);

-- Stat-only manifest of every indexed store file (KIT-T026/KIT-D024). Keyed on (relpath,
-- scope) so the SAME relpath in two scopes' stores never collides. The incremental sync
-- diffs on-disk {mtime,size} against this to find the dirty set, so an unchanged file is
-- never re-read. relpath matches items.file (e.g. tickets/KIT-T001-foo.md).
CREATE TABLE source_files (
  relpath TEXT NOT NULL,
  scope   TEXT NOT NULL,
  mtime   REAL,
  size    INTEGER,
  PRIMARY KEY (relpath, scope)
);

CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT);
`;

// Bump when SCHEMA changes shape — a DB stamped with an older version is dropped and rebuilt
// from scratch (the sync then full-populates into the fresh DB). This is the ONLY drop path,
// and it fires only on a genuine schema change, never on a routine sync. KIT-T026 added the
// source_files manifest (v2) + the index set the incremental sync / next-id / integrity scans
// need (v3): idx_items_file (per-file delete), idx_items_type, (scope,store,num), (item_id,ts).
export const SCHEMA_VERSION = '6'; // 6: items.fts_rowid points at the item's search row, so its body is read by rowid, not by a scan

// Newest mtime across every markdown file under an .ai store dir — the staleness signal
// for --if-stale. Takes the .ai dir directly so central-data stores (no nested .ai) work.
function newestMtime(aiDir) {
  let newest = 0;
  const walk = (dir) => {
    let entries;
    try {
      entries = readdirSync(dir, { withFileTypes: true });
    } catch {
      return;
    }
    for (const e of entries) {
      const p = join(dir, e.name);
      if (e.isDirectory()) walk(p);
      else if (e.name.endsWith('.md')) newest = Math.max(newest, statSync(p).mtimeMs);
    }
  };
  walk(aiDir);
  return newest;
}

// The store sources to union into the cache. A single root (`--root`) hydrates just that
// scope; otherwise EVERY registered project (projectAiDirs) plus claude-kit's own .ai —
// cross-scope (KIT-T031). De-duped by aiDir so the kit appearing in both the registry and
// as KIT_ROOT is counted once. Each source: { root, aiDir } — root seeds the scope-key
// fallback, aiDir is where the markdown lives.
export function hydrationSources(root, kitRoot = KIT_ROOT) {
  if (root) return [{ root, aiDir: join(root, '.ai') }];
  // A sealed runtime copy carries a snapshot .ai; the registry's `claude-kit` project is the live store.
  const sources = isSealedRuntime(kitRoot) ? [] : [{ root: kitRoot, aiDir: join(kitRoot, '.ai') }];
  for (const { aiDir } of projectAiDirs()) {
    // root = aiDir's parent for an in-repo store, else aiDir itself (central data has no
    // nested .ai); collectItems uses aiDir for the markdown and root only for the key.
    const root = aiDir.endsWith(join('', '.ai')) || /[\\/]\.ai$/.test(aiDir) ? dirname(aiDir) : aiDir;
    sources.push({ root, aiDir });
  }
  const seen = new Set();
  const unique = sources.filter((s) => {
    const k = resolve(s.aiDir);
    if (seen.has(k)) return false;
    seen.add(k);
    return true;
  });
  return withoutTempScopeClaims(unique);
}

// A throwaway store (a test fixture copying a live config) can claim a live scope key; where two
// stores share a key the non-temp one wins, so a fixture never replaces a real project's rows.
function withoutTempScopeClaims(sources) {
  const long = (p) => { try { return realpathSync.native(resolve(p)).toLowerCase(); } catch { return resolve(p).toLowerCase(); } };
  const temp = long(tmpdir());
  const isTemp = (s) => long(s.aiDir).startsWith(temp);
  const keyOf = (s) => { try { return readIdConfig(s.root, s.aiDir).key || ''; } catch { return ''; } };
  const keys = sources.map(keyOf);
  return sources.filter((s, i) => !(keys[i] && isTemp(s) && sources.some((o, j) => j !== i && keys[j] === keys[i] && !isTemp(o))));
}

// One comparable form for a path: resolved, de-linked (a repo's .ai is usually a junction into
// the central data repo), and case-folded on Windows.
function canonPath(p) {
  let out = resolve(p);
  try { out = realpathSync(out); } catch { /* absent — the resolved form is the best we have */ }
  return process.platform === 'win32' ? out.toLowerCase() : out;
}

// Is this store root one the machine has ADOPTED — i.e. does its .ai appear in the project
// registry (or is it the kit's own)? KIT-T164: a store declares its own scope via ids.key, and
// a single-root hydrate REPLACES every row for the scope it declares. Since storeRoot() accepts
// the nearest ancestor holding .ai/config.yml, any throwaway directory on disk can claim a live
// key — and one Edit inside it wipes that scope wholesale (MEASURED: KIT went 56 open → 1).
// Registration is the only signal that separates a real project from a squatter, so it gates
// writes to the SHARED cache. Cross-scope hydrates are already registry-driven, so an
// unregistered store was never reachable there either — this closes the write-site hole.
// Is this the SHARED cache — the one every registered project's rows live in — as opposed to a
// caller-owned db (a test fixture's, an explicit `--db`)? Only the shared one needs guarding.
export function isSharedDb(dbPath) {
  return canonPath(dbPath) === canonPath(defaultDbPath());
}

export function isRegisteredStore(root) {
  if (!root) return false;
  const known = new Set(isSealedRuntime(KIT_ROOT) ? [] : [canonPath(join(KIT_ROOT, '.ai'))]);
  for (const { aiDir } of projectAiDirs()) known.add(canonPath(aiDir));
  // <root>/.ai for an in-repo store; root itself for a central-data store (which IS the .ai dir).
  return known.has(canonPath(join(root, '.ai'))) || known.has(canonPath(root));
}

// The sidecar WAL/SHM files would otherwise carry stale pages into the new DB.
function discard(dbPath) {
  for (const ext of ['', '-wal', '-shm']) rmSync(dbPath + ext, { force: true });
}

const isDamaged = (e) => /SQLITE_CORRUPT|SQLITE_NOTADB|malformed|not a database/i.test(`${(e && e.code) || ''} ${(e && e.message) || e}`);

// Open the DB for a sync, recreating it from scratch when it is absent OR stamped with an
// older schema. A fresh DB is the natural full-populate path (rm db + sync reproduces the
// same set, KIT-T004) — the sync below sees an empty manifest and treats every file as new.
function openForSync(open, dbPath, lockWaitMs) {
  mkdirSync(dirname(dbPath), { recursive: true });
  const writer = () => open(dbPath, { busyTimeoutMs: lockWaitMs });
  let db = existsSync(dbPath) ? writer() : null;
  let fresh = !db;
  if (db) {
    let version = '';
    try {
      version = (db.all("SELECT value FROM meta WHERE key='schema_version'")[0] || {}).value || '';
    } catch (e) {
      // A locked cache is unread, not outdated: it must not be discarded.
      if (isLockError(e)) { db.close(); throw e; }
      version = ''; // pre-source_files schema (no/old meta) → must rebuild
    }
    if (version !== SCHEMA_VERSION) {
      db.close();
      discard(dbPath);
      db = null;
      fresh = true;
    }
  }
  if (!db) {
    db = writer();
    db.exec('PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON;');
    db.exec(SCHEMA);
    db.run('INSERT INTO meta (key, value) VALUES (?,?)', ['schema_version', SCHEMA_VERSION]);
  }
  return { db, fresh };
}

// `root` defaults to undefined → cross-scope. Pass an explicit root for single-scope.
//
// INCREMENTAL SYNC (KIT-T026/KIT-D024): no drop-and-rebuild. The DB carries a stat-only
// manifest (source_files); each sync stats every store file, diffs against the manifest, and
// touches ONLY the dirty set — new/changed files are re-parsed + re-upserted, deleted files
// have their rows removed, unchanged files are skipped entirely (never read, never written).
// A full populate happens only as the natural result of syncing into a fresh/empty DB, so
// `rm db + sync` still reproduces the cache exactly.
//
// `lockWaitMs` is how long a write waits on another process's lock (KIT-T2251); a caller that
// runs its own retry passes 0. A sync with nothing to write takes no write lock.
// `files` limits the comparison to those store files; a database that has to be built is built whole.
export async function hydrate(options = {}) {
  const dbPath = options.dbPath || defaultDbPath();
  const run = () => sync({ ...options, dbPath });
  try {
    try {
      return await run();
    } catch (e) {
      // Everything in it comes from the store files.
      if (!isDamaged(e)) throw e;
      discard(dbPath);
      return await run();
    }
  } catch (e) {
    markFailed(dbPath, e && e.message ? e.message : e);
    throw e;
  }
}

async function sync({ root, files, dbPath, ifStale = false, allowUnregistered = false, lockWaitMs = lockTimeoutMs() }) {
  // KIT-T164 — the shared cache is only writable by ADOPTED stores. A single-root hydrate
  // replaces every row for the scope that root's config declares, so an unregistered store
  // claiming a live key would delete that scope's real rows as "missing". Gated on the SHARED
  // db only: a caller that names its own dbPath (every test fixture, `--db`) owns that file and
  // is free to hydrate anything into it. Refusing is a SKIP, not a throw — the caller's file
  // write already succeeded and must not be undone by a cache side-effect (fail-open).
  if (root && !allowUnregistered && isSharedDb(dbPath) && !isRegisteredStore(root)) {
    process.stderr.write(
      `hydrate-db: '${root}' is not a registered project — its .ai store was NOT hydrated into the shared cache.\n` +
      `  It declares a scope key of its own, and hydrating it would replace that whole scope's rows (KIT-T164).\n` +
      `  Adopt it (node scripts/init-project.mjs) or hydrate to a private cache (--db <path>).\n`,
    );
    return { ok: false, reason: 'unregistered-root', root, dbPath };
  }
  const open = await resolveEngine();
  if (!open) {
    return { ok: false, reason: 'no-engine', engine: null };
  }

  const sources = hydrationSources(root);

  if (ifStale && existsSync(dbPath)) {
    const dbAge = statSync(dbPath).mtimeMs;
    const newest = Math.max(0, ...sources.map((s) => newestMtime(s.aiDir)));
    if (newest <= dbAge) {
      return { ok: true, skipped: true, dbPath };
    }
  }

  const { db, fresh } = openForSync(open, dbPath, lockWaitMs);
  const countItems = () => (db.all('SELECT COUNT(*) n FROM items')[0] || {}).n || 0;
  const done = (counts, items) => ({ ok: true, dbPath, engine: db.name, items, scopes: sources.length, ...counts, fresh });
  let writing = false;
  try {
    const plan = files && !fresh ? planFiles(db, sources, files) : planSync(db, sources);
    // A true no-op writes literally nothing — the efficiency invariant (KIT-T026).
    if (!fresh && !hasWork(plan)) return done({ reparsed: 0, deleted: 0 }, countItems());

    // IMMEDIATE takes the write lock up front: the busy wait applies to it, never to a
    // transaction that reads first and then asks to write.
    db.exec('BEGIN IMMEDIATE');
    writing = true;
    const counts = applyPlan(db, plan);
    const itemCount = countItems();
    if (fresh || counts.reparsed || counts.deleted) {
      const setMeta = (k, v) => db.run(
        'INSERT INTO meta (key, value) VALUES (?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value', [k, String(v)]);
      setMeta('hydrated_at', new Date().toISOString());
      setMeta('source_root', sources.map((s) => resolve(s.aiDir)).join(';'));
      setMeta('item_count', itemCount);
    }
    db.exec('COMMIT');
    return done(counts, itemCount);
  } catch (e) {
    if (writing) try { db.exec('ROLLBACK'); } catch { /* already closed/failed */ }
    throw e;
  } finally {
    db.close();
  }
}

async function main() {
  const args = process.argv.slice(2);
  let root; // undefined → cross-scope (all registered projects + kit); --root forces single
  let dbPath = defaultDbPath();
  let named = false;
  let ifStale = false;
  let allowUnregistered = false;
  let files; // --files: the changed store files, one path a line on standard input
  for (let i = 0; i < args.length; i++) {
    if (args[i] === '--files') files = readFileSync(0, 'utf8').split('\n').map((s) => s.trim()).filter(Boolean);
    if (args[i] === '--root') root = args[++i];
    if (args[i] === '--db') { dbPath = args[++i]; named = true; }
    else if (args[i] === '--if-stale') ifStale = true;
    else if (args[i] === '--allow-unregistered') allowUnregistered = true;
  }
  const r = await hydrate({ root, files, dbPath, ifStale, allowUnregistered });
  if (!r.ok && r.reason === 'unregistered-root') {
    process.stderr.write(
      'hydrate-db: pass --allow-unregistered to hydrate it anyway (it WILL replace that scope\'s rows).\n');
    process.exit(1);
  }
  if (!r.ok && r.reason === 'no-engine') {
    process.stderr.write(
      'hydrate-db: no SQLite engine (install better-sqlite3 or run on Node 22+ for node:sqlite).\n' +
      'Queries will fall back to a markdown scan; the cache is optional.\n',
    );
    // The cache is never a hard dependency, but a caller that names what to bring level must hear that it was not.
    process.exit(named || files ? 1 : 0);
  }
  if (r.skipped) {
    process.stdout.write(`hydrate-db: up to date (${dbPath}).\n`);
    return;
  }
  process.stdout.write(`hydrate-db: ${r.items} items -> ${dbPath} [${r.engine}]\n`);
}

if (isMain(import.meta.url)) {
  main().catch((e) => {
    process.stderr.write('hydrate-db: ' + (e && e.message ? e.message : e) + '\n');
    process.exit(1);
  });
}
