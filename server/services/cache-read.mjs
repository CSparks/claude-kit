// Cache-READ layer (KIT-D044). Every read is served from the per-project SQLite FTS5 cache
// through q.mjs's dbOpen — which verifies staleness and REHYDRATES from the markdown truth
// before answering, exactly as the CLI does. The API never opens the DB any other way and
// never writes it; the backend process sets `assumeFresh` and keeps the cache fresh in the background instead (backend.mjs).
// `openFresh` hands back a fresh handle (caller closes); the fetchers are
// pure reads over it with EXPLICIT columns and bound `?` params (no SELECT *, no string SQL).

import { dbOpen } from '../../scripts/q-lib.mjs';
import { ApiError } from '../lib/errors.mjs';
import { STATUS } from '../lib/status.mjs';

// One place naming the open lifecycle statuses, so the counts + list queries agree.
const OPEN_STATUSES = ['todo', 'doing', 'review'];
const OPEN_PLACEHOLDERS = OPEN_STATUSES.map(() => '?').join(',');

export async function openFresh(config) {
  const { handle, wasStale } = await dbOpen(config.hydrateRoot, config.dbPath, { assumeFresh: !!config.assumeFresh });
  if (!handle) {
    throw new ApiError(STATUS.SERVER_ERROR, 'no SQLite engine — cannot serve from the cache', 'no_cache');
  }
  return { handle, wasStale };
}

// Single-shot: open fresh, run fn(handle), always close.
export async function withCache(config, fn) {
  const { handle, wasStale } = await openFresh(config);
  try {
    return await fn(handle, { wasStale });
  } finally {
    handle.close();
  }
}

// Open/review ticket counts for one scope.
export function fetchCounts(handle, key) {
  const rows = handle.all(
    `SELECT status, COUNT(*) AS n FROM items
     WHERE scope = ? AND store = 'tickets' AND archived = 0 AND status IN (${OPEN_PLACEHOLDERS})
     GROUP BY status`,
    [key, ...OPEN_STATUSES],
  );
  let open = 0;
  let review = 0;
  for (const r of rows) {
    open += r.n;
    if (r.status === 'review') review = r.n;
  }
  return { open, review };
}

// The newest history stamp of any item in one scope (`YYYY-MM-DDTHH:MM`), null when the scope has none.
export function fetchLastActivity(handle, key) {
  const row = handle.all(
    `SELECT MAX(history.ts) AS ts FROM history JOIN items ON items.id = history.item_id
     WHERE items.scope = ?`,
    [key],
  )[0];
  return row?.ts || null;
}

// A scope's tickets, optionally filtered to one status. Active board only (archived excluded).
export function fetchTickets(handle, key, status) {
  const where = ['scope = ?', "store = 'tickets'", 'archived = 0'];
  const params = [key];
  if (status) {
    where.push('status = ?');
    params.push(status);
  }
  return handle.all(
    `SELECT id, type, status, priority, title, milestone, fts_rowid FROM items
     WHERE ${where.join(' AND ')}`,
    params,
  );
}

// Done tickets (active or archived) whose latest close event is at or after `since` (`YYYY-MM-DDTHH:MM`),
// each with `closed_at`, that close event's stamp. A done ticket with no close event is left out.
export function fetchClosedTickets(handle, key, since) {
  return handle.all(
    `SELECT items.id, items.type, items.status, items.priority, items.title, items.milestone, items.fts_rowid,
            MAX(history.ts) AS closed_at
     FROM items JOIN history ON history.item_id = items.id
     WHERE items.scope = ? AND items.store = 'tickets' AND items.status = 'done'
       AND history.event = 'status' AND history.detail LIKE ?
     GROUP BY items.id
     HAVING MAX(history.ts) >= ?`,
    [key, '%→ done%', since],
  );
}

// The stored body of the item whose search row is `ftsRowid` ('' when there is none).
export function fetchBody(handle, ftsRowid) {
  return handle.all('SELECT body FROM items_fts WHERE rowid = ?', [ftsRowid])[0]?.body ?? '';
}

// One ticket's cache rows: the item, its stored body (FTS copy), history events, and edges.
// Returns null when the id is absent from the scope.
export function fetchTicket(handle, key, id) {
  const item = handle.all(
    `SELECT id, scope, store, type, status, priority, title, parent, milestone, num, archived, file, fts_rowid
     FROM items WHERE id = ? AND scope = ?`,
    [id, key],
  )[0];
  if (!item) return null;
  const bodyRow = handle.all('SELECT body FROM items_fts WHERE rowid = ?', [item.fts_rowid])[0];
  const history = handle.all(
    'SELECT ts, event, detail FROM history WHERE item_id = ? ORDER BY ts',
    [id],
  );
  const links = handle.all('SELECT rel, to_id FROM links WHERE from_id = ?', [id]);
  return { item, body: bodyRow ? bodyRow.body : '', history, links };
}

// A scope's items in a non-ticket store (questions | decisions | inbox | notes …).
export function fetchStore(handle, key, store) {
  return handle.all(
    `SELECT id, type, status, title FROM items
     WHERE scope = ? AND store = ? AND archived = 0`,
    [key, store],
  );
}
