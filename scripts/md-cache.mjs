// md-cache — refreshes the web cache for one store item and proves it (KIT-T1901): hydrate the cache file the running web server
// reads, re-read the row and compare it with the file, then (tickets) read until the server's own answer is newer than the write.
//   cacheTarget(dir?)                          -> { dbPath, port, fromServer }
//   cachedBody(dbPath, id)                     -> { body } | { error }
//   settlePage({ port, item, since, ... })     -> { ok, checked, reason? }
//   refreshCache(item, { since, ...injected }) -> { ok, dbPath, reason? }; never throws

import { existsSync } from 'node:fs';
import { isAbsolute } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';
import { parseItem } from './db-parse.mjs';
import { resolveEngine } from './db-engine.mjs';
import { defaultDbPath, hydrate, isRegisteredStore } from './hydrate-db.mjs';
import { HOST, liveLease, webDir } from '../hooks/lib/web-ui.mjs';

const READ_LOCK_WAIT_MS = 5 * 1000;
const PAGE_TRIES = 16;
const PAGE_GAP_MS = 500;
const HTTP_OK = 200;
const TICKET_FILE = /[\\/]tickets[\\/]/;
const CACHE_FILE = /\.db$/;

/** The cache file the live web server reads (its lease names it, when the file exists), else this process's default file. */
export function cacheTarget(dir = webDir()) {
  const lease = liveLease(dir);
  const named = lease?.dbPath;
  const fromServer = typeof named === 'string' && isAbsolute(named) && CACHE_FILE.test(named) && existsSync(named);
  return { dbPath: fromServer ? named : defaultDbPath(), port: lease?.port ?? 0, fromServer };
}

export async function cachedBody(dbPath, id) {
  const open = await resolveEngine();
  if (!open) return { error: 'no SQLite engine is available to read the cache back' };
  if (!existsSync(dbPath)) return { error: `there is no cache file at ${dbPath}` };
  const handle = open(dbPath, { readOnly: true, busyTimeoutMs: READ_LOCK_WAIT_MS });
  try {
    const row = handle.all('SELECT f.body AS body FROM items i JOIN items_fts f ON f.rowid = i.fts_rowid WHERE i.id = ?', [id])[0];
    return row ? { body: row.body } : { error: `${id} is not in the cache at ${dbPath}` };
  } finally {
    handle.close();
  }
}

const ticks = (text) => (String(text).match(/`/g) || []).length;

/** The web server keeps saved answers and refreshes one on the next read; this reads until its answer for the ticket is newer than the write. */
export async function settlePage({ port, item, since, fetchFn = fetch, tries = PAGE_TRIES, gapMs = PAGE_GAP_MS }) {
  if (!port || !TICKET_FILE.test(item.path)) return { ok: true, checked: false };
  const url = `http://${HOST}:${port}/api/projects/${item.id.split('-')[0]}/tickets/${item.id}`;
  for (let attempt = 0; attempt < tries; attempt += 1) {
    try {
      const res = await fetchFn(url);
      if (res.status === HTTP_OK && Date.parse((await res.json())?.meta?.cachedAt) >= since) return { ok: true, checked: true };
    } catch { /* the next read tries again */ }
    await delay(gapMs);
  }
  return { ok: false, checked: true, reason: `the web server still answers ${item.id} with what it saved before the write (${url})` };
}

async function verifyRow(item, dbPath, readBack) {
  const got = await readBack(dbPath, item.id);
  if (got.error) return got.error;
  const expected = parseItem(item.path, 'tickets').body;
  if (got.body === expected) return '';
  return `the cache at ${dbPath} holds a different body for ${item.id} than the file (${ticks(got.body)} backticks cached, ${ticks(expected)} in the file)`;
}

/** Hydrates the item's repo into the cache the web server reads, then proves the row and the served answer match the file. */
export async function refreshCache(item, { since = Date.now(), target = cacheTarget(), hydrateFn = hydrate, readBack = cachedBody, registered = isRegisteredStore, settle = settlePage } = {}) {
  const { dbPath } = target;
  const fail = (reason) => ({ ok: false, dbPath, reason });
  try {
    if (!item.root) return fail(`no repo root is known for ${item.project}`);
    if (!registered(item.root)) return fail(`${item.root} is not a registered project, so it may not be hydrated into the shared cache`);
    const result = await hydrateFn({ root: item.root, dbPath });
    if (result?.ok === false) return fail(`the hydrate was skipped (${result.reason})`);
    const mismatch = await verifyRow(item, dbPath, readBack);
    if (mismatch) return fail(mismatch);
    const page = await settle({ port: target.port, item, since });
    return page.ok ? { ok: true, dbPath, page } : fail(page.reason);
  } catch (e) {
    return fail(`the cache refresh failed: ${e.message}`);
  }
}
