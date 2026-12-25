// item-front.mjs — every item's frontmatter in the cache, in a table of its own beside the versioned schema (KIT-T2283).
//
//   frontFields(block)                 -> { key: value } of a frontmatter block; a key with no value is ''
//   heldFronts(db, scope)              -> Map<relpath, { mtime, size }> what the table holds; empty while there is no table
//   heldFront(db, scope, relpath)      -> the same for one file
//   filesClaiming(db, scope, id)       -> the files whose block names the id
//   writeFront(db, scope, relpath, stat, fields) / deleteFront(db, scope, relpath)   inside the sync's write transaction
//
// A kit version that does not know the table shares the database and refreshes items without it. Each row therefore
// carries the file's time and size as read: it holds only while they equal the file's row in source_files, and a
// reader treats any other row as not read. All keys are kept, so a new reader needs no new column.

import { field } from './frontmatter.mjs';

const TABLE = `CREATE TABLE IF NOT EXISTS item_front (
  relpath TEXT NOT NULL,
  scope   TEXT NOT NULL,
  mtime   REAL,
  size    INTEGER,
  fields  TEXT NOT NULL,
  PRIMARY KEY (scope, relpath)
) WITHOUT ROWID`;
const KEY_LINE = /^([A-Za-z_][\w-]*):/gm;
// The items table holds these two, as the same parser read them.
const IN_ITEMS = new Set(['title', 'summary']);

export function frontFields(block) {
  const keys = new Set([...block.matchAll(KEY_LINE)].map((m) => m[1]).filter((key) => !IN_ITEMS.has(key)));
  return Object.fromEntries([...keys].map((key) => [key, field(block, key)]));
}

const hasTable = (db) => db.all("SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'item_front'").length > 0;

export const createFronts = (db) => db.exec(TABLE);

export function heldFronts(db, scope) {
  const rows = hasTable(db) ? db.all('SELECT relpath, mtime, size FROM item_front WHERE scope = ?', [scope]) : [];
  return new Map(rows.map((r) => [r.relpath, r]));
}

export const heldFront = (db, scope, relpath) =>
  (hasTable(db) ? db.all('SELECT mtime, size FROM item_front WHERE scope = ? AND relpath = ?', [scope, relpath])[0] : undefined);

// The files whose frontmatter names this id. The caller has the table (createFronts).
export const filesClaiming = (db, scope, id) =>
  db.all("SELECT relpath FROM item_front WHERE scope = ? AND json_extract(fields, '$.id') = ? ORDER BY relpath", [scope, id]).map((r) => r.relpath);

export function writeFront(db, scope, relpath, stat, fields) {
  db.run(
    `INSERT INTO item_front (relpath, scope, mtime, size, fields) VALUES (?,?,?,?,?)
     ON CONFLICT(scope, relpath) DO UPDATE SET mtime=excluded.mtime, size=excluded.size, fields=excluded.fields`,
    [relpath, scope, stat.mtimeMs, stat.size, JSON.stringify(fields)],
  );
}

export const deleteFront = (db, scope, relpath) =>
  db.run('DELETE FROM item_front WHERE scope = ? AND relpath = ?', [scope, relpath]);
