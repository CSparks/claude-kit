// hydrate-sync.mjs — the incremental sync of .ai store files into an open cache (KIT-T026).
//
//   planSync(db, sources) -> the files to re-parse and the files gone, found without any write lock
//   applyPlan(db, plan)   -> { reparsed, deleted }; call inside a BEGIN IMMEDIATE transaction
//   fillPlans(db, sources, size) -> plans, one after another, for what an older kit version left unread (hydrate-fill.mjs)
//
// Parsing happens in planSync so the write lock is held only for the row writes (KIT-T2251).
// applyPlan re-checks every planned file under the lock: another writer may have synced it since.

import { statSync, existsSync } from 'node:fs';
import { join, resolve, sep } from 'node:path';
import { rowFromScan } from './db-parse.mjs';
import { statStoreFiles, storeEntry, readIdConfig } from './id-utils.mjs';
import { createFronts, deleteFront, filesClaiming, heldFront, heldFronts, writeFront } from './item-front.mjs';

// Insert one parsed item's rows across every table. The inverse of deleteItemRows — together
// they make a per-file re-parse a delete-then-insert of EXACTLY that item's rows, leaving
// every other item untouched.
function insertItem(db, it) {
  db.run(
    `INSERT INTO items (id, scope, store, type, status, priority, title, summary, body_len, parent, milestone, num, archived, file)
     VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?)`,
    [it.id, it.scope, it.store, it.type, it.status, it.priority, it.title,
      it.summary || null, (it.body || '').length,
      it.parent || null, it.milestone || null, it.num, it.archived, it.file],
  );
  db.run('INSERT INTO items_fts (id, title, body) VALUES (?,?,?)', [it.id, it.title || '', it.body || '']);
  db.run('UPDATE items SET fts_rowid = last_insert_rowid() WHERE id = ?', [it.id]);

  for (const a of it.aka) db.run('INSERT INTO aka (item_id, alias) VALUES (?,?)', [it.id, a]);

  insertLinks(db, it);

  if (it.producedBy || it.informs.length) {
    // a work item that produces a doc shows up as an artifact edge; informs is many
    for (const inf of it.informs.length ? it.informs : [null]) {
      db.run('INSERT INTO artifacts (path, produced_by, informs) VALUES (?,?,?)', [it.file, it.producedBy || it.id, inf]);
    }
  }

  for (const h of it.history) {
    db.run('INSERT INTO history (item_id, ts, event, detail) VALUES (?,?,?,?)', [it.id, h.ts, h.event, h.detail]);
  }
}

function insertLinks(db, it) {
  const edge = (rel, to) => { if (to) db.run('INSERT INTO links (from_id, rel, to_id) VALUES (?,?,?)', [it.id, rel, to]); };
  for (const to of it.links) edge('link', to);
  if (it.parent) edge('parent', it.parent);
  edge('regressed_from', it.regressedFrom);
  edge('introduced_by', it.introducedBy);
  // commit↔ticket foreign keys (KIT-T026): ticket→commit-sha edges, so a commit→ticket
  // lookup is an indexed idx_links_to scan (the agent-retrieval cross-ref, KIT-T004).
  edge('caused_by', it.causingCommit);
  edge('fixed_by', it.fixedCommit);
  // supersede edges (KIT-T024) — newer→older (supersedes) + older→newer (superseded_by),
  // so a backlinks/chain walk resolves a supersede chain like the regression chains do.
  edge('supersedes', it.supersedes);
  edge('superseded_by', it.supersededBy);
  edge('amends', it.amends); // the field's text, references and clause numbers as written
}

// What an older kit version left out of an item it read. Two files may claim one id: only the one held is written.
function refreshLinks(db, it) {
  if (!db.all('SELECT 1 FROM items WHERE id = ? AND file = ?', [it.id, it.file]).length) return;
  db.run('DELETE FROM links WHERE from_id = ?', [it.id]);
  insertLinks(db, it);
}

// Drop every row a single item id owns — the inverse of insertItem. artifacts has no item_id
// column, so it is keyed by the file path the artifact edge was inserted with (it.file).
function deleteItemRows(db, id, file) {
  db.run('DELETE FROM items_fts WHERE rowid = (SELECT fts_rowid FROM items WHERE id = ?)', [id]);
  db.run('DELETE FROM items WHERE id = ?', [id]);
  db.run('DELETE FROM aka WHERE item_id = ?', [id]);
  db.run('DELETE FROM links WHERE from_id = ?', [id]);
  db.run('DELETE FROM history WHERE item_id = ?', [id]);
  if (file) db.run('DELETE FROM artifacts WHERE path = ? AND produced_by = ?', [file, id]);
}

// Gives the ids the file held.
function deleteFileRows(db, relpath, scope) {
  const rows = db.all('SELECT id, file FROM items WHERE file = ? AND scope = ?', [relpath, scope]);
  for (const r of rows) deleteItemRows(db, r.id, r.file);
  return rows.map((r) => r.id);
}

// Two files may claim one id, and the one read last holds it. Once that one is gone, the other gets its item back.
function giveBack(db, s, ids) {
  for (const id of ids) {
    if (db.all('SELECT 1 FROM items WHERE id = ?', [id]).length) continue;
    for (const relpath of filesClaiming(db, s.scope, id)) {
      const now = statNow(s.aiDir, storeEntry(relpath));
      const it = now && rowFromScan(s.aiDir, now, s.key);
      if (!it || it.id !== id) continue;
      insertItem(db, it);
      break;
    }
  }
}

const sameStat = (row, e) => !!row && !!e && row.mtime === e.mtimeMs && row.size === e.size;

function statNow(aiDir, e) {
  try {
    const st = statSync(join(aiDir, e.relpath));
    return { ...e, mtimeMs: st.mtimeMs, size: st.size };
  } catch {
    return null;
  }
}

// The diff is per SOURCE, since each source carries one scope's stores: an item id moves scopes
// only by changing its id prefix, which also changes the file, so (scope, relpath) is a stable
// manifest key. Only that scope's manifest rows enter the diff, else a cross-scope sync would
// delete another scope's files as "missing". A fresh DB has none, so every file is new.
export function planSync(db, sources) {
  return sources.map((s) => {
    const { key } = readIdConfig(s.root, s.aiDir);
    const scope = key || '';
    // STAT every store file — no content reads of unchanged files.
    const onDisk = statStoreFiles(s.aiDir);
    const present = new Set(onDisk.map((e) => e.relpath));
    const stored = new Map(
      db.all('SELECT relpath, scope, mtime, size FROM source_files WHERE scope = ?', [scope])
        .map((r) => [r.relpath, r]),
    );
    return {
      aiDir: s.aiDir,
      key,
      scope,
      changed: onDisk.filter((e) => !sameStat(stored.get(e.relpath), e))
        .map((e) => ({ entry: e, item: rowFromScan(s.aiDir, e, key) })),
      gone: [...stored.keys()].filter((relpath) => !present.has(relpath)),
    };
  });
}

// Plans of up to `size` files each, for every file read without its frontmatter: items an older kit version read hold
// neither that row nor a link added since. The first run reads every file, so never on a caller's path.
export function* fillPlans(db, sources, size) {
  for (const s of sources) {
    const { key } = readIdConfig(s.root, s.aiDir);
    const scope = key || '';
    const fronts = heldFronts(db, scope);
    const files = db.all('SELECT relpath, mtime AS mtimeMs, size FROM source_files WHERE scope = ?', [scope]);
    const present = new Set(files.map((f) => f.relpath));
    let gone = [...fronts.keys()].filter((relpath) => !present.has(relpath));
    const behind = files.filter((f) => !sameStat(fronts.get(f.relpath), f));
    for (let at = 0; at < behind.length || gone.length; at += size) {
      const changed = behind.slice(at, at + size)
        .map((f) => statNow(s.aiDir, storeEntry(f.relpath)))
        .filter(Boolean) // gone since: the next comparison drops it
        .map((e) => ({ entry: e, item: rowFromScan(s.aiDir, e, key) }));
      yield [{ aiDir: s.aiDir, key, scope, changed, gone }];
      gone = [];
    }
  }
}

// The same plan for named files only, so a watcher that knows what changed lists no store folder. A path outside every
// source, or not an item file, is ignored.
export function planFiles(db, sources, files) {
  const fold = (p) => (process.platform === 'win32' ? p.toLowerCase() : p);
  return sources.map((s) => {
    const { key } = readIdConfig(s.root, s.aiDir);
    const scope = key || '';
    const base = resolve(s.aiDir) + sep;
    const changed = [];
    const gone = [];
    for (const file of files) {
      const full = resolve(file);
      if (!fold(full).startsWith(fold(base))) continue;
      const entry = storeEntry(full.slice(base.length).split(sep).join('/'));
      if (!entry) continue;
      const row = db.all('SELECT mtime, size FROM source_files WHERE relpath = ? AND scope = ?', [entry.relpath, scope])[0];
      const now = statNow(s.aiDir, entry);
      if (!now) {
        if (row) gone.push(entry.relpath);
      } else if (!sameStat(row, now) || !sameStat(heldFront(db, scope, entry.relpath), now)) changed.push({ entry: now, item: rowFromScan(s.aiDir, now, key) });
    }
    return { aiDir: s.aiDir, key, scope, changed, gone };
  });
}

export const hasWork =(plan) => plan.some((s) => s.changed.length || s.gone.length);

export function applyPlan(db, plan) {
  let reparsed = 0;
  let deleted = 0;
  createFronts(db);
  const manifestRow = (relpath, scope) =>
    db.all('SELECT mtime, size FROM source_files WHERE relpath = ? AND scope = ?', [relpath, scope])[0];
  for (const s of plan) {
    for (const { entry, item } of s.changed) {
      const now = statNow(s.aiDir, entry);
      const prev = manifestRow(entry.relpath, s.scope);
      const itemHeld = sameStat(prev, now);
      if (!now || (itemHeld && sameStat(heldFront(db, s.scope, entry.relpath), now))) continue;
      const it = sameStat({ mtime: entry.mtimeMs, size: entry.size }, now) ? item : rowFromScan(s.aiDir, now, s.key);
      writeFront(db, s.scope, entry.relpath, now, it.front);
      reparsed++;
      if (itemHeld) {
        refreshLinks(db, it);
        continue;
      }
      // Replace this file's existing rows before inserting the fresh parse, so an edit that
      // renames the item's id still leaves no orphan rows for this file.
      const held = prev ? deleteFileRows(db, entry.relpath, s.scope) : [];
      deleteItemRows(db, it.id, it.file);
      insertItem(db, it);
      giveBack(db, s, held);
      db.run(
        `INSERT INTO source_files (relpath, scope, mtime, size) VALUES (?,?,?,?)
         ON CONFLICT(relpath, scope) DO UPDATE SET mtime=excluded.mtime, size=excluded.size`,
        [entry.relpath, s.scope, now.mtimeMs, now.size],
      );
    }
    for (const relpath of s.gone) {
      if (existsSync(join(s.aiDir, relpath))) continue;
      deleteFront(db, s.scope, relpath);
      if (!manifestRow(relpath, s.scope)) continue;
      giveBack(db, s, deleteFileRows(db, relpath, s.scope));
      db.run('DELETE FROM source_files WHERE relpath = ? AND scope = ?', [relpath, s.scope]);
      deleted++;
    }
  }
  return { reparsed, deleted };
}
