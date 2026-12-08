#!/usr/bin/env node
// Every cached item points at its own search row (items.fts_rowid), so a ticket's body is read by rowid and an update or delete
// removes its search row by rowid, never by scanning the whole search table for an id. Checked over a sync, an edit and a delete.
// Run: node scripts/db-fts-rowid.test.mjs

import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import assert from 'node:assert/strict';
import { hydrate } from './hydrate-db.mjs';
import { resolveEngine } from './db-engine.mjs';

const root = mkdtempSync(join(tmpdir(), 'kit-fts-'));
const ai = join(root, '.ai');
mkdirSync(join(ai, 'tickets'), { recursive: true });
writeFileSync(join(ai, 'config.yml'), 'ids:\n  key: "FTS"\n  pad: 3\n');
const ticket = (n, body) => writeFileSync(join(ai, 'tickets', `FTS-T00${n}-t.md`), `---\nid: FTS-T00${n}\ntitle: ticket ${n}\ntype: feature\nstatus: todo\npriority: high\n---\n${body}\n`);
for (const n of [1, 2, 3]) ticket(n, `body ${n} about turbines`);
const dbPath = join(root, '.cache', 'workflow.db');
const engine = await resolveEngine();
const rows = (sql, params = []) => { const db = engine(dbPath); const out = db.all(sql, params); db.close(); return out; };

let fail = 0;
const t = async (name, fn) => { try { await fn(); console.log(`  ok    ${name}`); } catch (e) { fail += 1; console.log(`  FAIL  ${name}\n        ${e.message}`); } };
const lost = () => rows('SELECT i.id FROM items i LEFT JOIN items_fts f ON f.rowid = i.fts_rowid WHERE f.id IS NULL OR f.id <> i.id');

await hydrate({ root, dbPath });

await t('after a sync every item points at the search row that carries its own id and body', () => {
  assert.deepEqual(lost(), []);
  assert.equal(rows('SELECT f.body FROM items_fts f WHERE f.rowid = (SELECT fts_rowid FROM items WHERE id = ?)', ['FTS-T002'])[0].body.trim(), 'body 2 about turbines');
});

await t('a body read by rowid is a lookup, not a scan of the search table', () => {
  const plan = (where) => rows(`EXPLAIN QUERY PLAN SELECT body FROM items_fts WHERE ${where} = ?`, [1]).map((r) => r.detail).join(' ');
  assert.match(plan('rowid'), /INDEX 0:=/, 'the rowid form is an equality lookup');
  assert.doesNotMatch(plan('id'), /INDEX 0:=/, 'the id form is the scan this replaces');
});

await t('an edited ticket keeps one search row with the new body; a deleted ticket leaves none', async () => {
  ticket(2, 'body 2 now about quokkas');
  await hydrate({ root, dbPath });
  assert.deepEqual(lost(), []);
  assert.equal(rows('SELECT COUNT(*) c FROM items_fts WHERE id = ?', ['FTS-T002'])[0].c, 1);
  assert.match(rows('SELECT body FROM items_fts WHERE rowid = (SELECT fts_rowid FROM items WHERE id = ?)', ['FTS-T002'])[0].body, /quokkas/);
  rmSync(join(ai, 'tickets', 'FTS-T003-t.md'));
  await hydrate({ root, dbPath });
  assert.equal(rows('SELECT COUNT(*) c FROM items_fts WHERE id = ?', ['FTS-T003'])[0].c, 0);
  assert.equal(rows('SELECT COUNT(*) c FROM items_fts')[0].c, rows('SELECT COUNT(*) c FROM items')[0].c);
});

rmSync(root, { recursive: true, force: true });
process.exit(fail ? 1 : 0);
