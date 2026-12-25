// Another q writing the shared index between a refresh's read and its write (KIT-T2297): the refresh still
// succeeds and leaves one row per path.
// Run: node scripts/code-index-race.test.mjs
import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { listIndexable, openIndex, refreshIndex } from './code-index.mjs';

const work = mkdtempSync(join(tmpdir(), 'kit-index-race-'));
const root = join(work, 'repo');
const dbPath = join(work, 'index.db');
let failed = 0;

// `db`, running `intrude` once just before its first write transaction opens.
function interrupted(db, intrude) {
  let done = false;
  return {
    ...db,
    exec(sql) {
      if (!done && sql.startsWith('BEGIN')) { done = true; intrude(); }
      return db.exec(sql);
    },
  };
}

async function refresh(db) {
  const r = await refreshIndex(root, { db, files: listIndexable(root) });
  r.handle?.close();
  return r;
}

async function test(name, body) {
  try { await body(); console.log(`ok    ${name}`); } catch (e) { failed++; console.log(`FAIL  ${name}: ${e.message}`); }
}

const rows = (db) => db.all('SELECT path FROM files ORDER BY path').map((r) => r.path);
const bodies = (db) => db.all('SELECT COUNT(*) AS n FROM content')[0].n;

try {
  mkdirSync(root);
  writeFileSync(join(root, 'a.js'), 'export const alpha = 1;\n');
  const db = await openIndex(root, dbPath);
  if (!db) console.log('code-index-race: no SQLite engine, skipped');
  else {
    const other = await openIndex(root, dbPath);
    const otherWrites = (rel) => () => other.run('INSERT INTO files (path, kind, lang, mtime, size, lines) VALUES (?, ?, ?, 0, 0, 0)', [rel, 'code', 'js/ts']);

    await test('a new path another q inserted meanwhile does not fail the refresh', async () => {
      await refresh(interrupted(db, otherWrites('a.js')));
      assert.deepEqual(rows(db), ['a.js']);
      assert.equal(bodies(db), 1);
    });

    await test('a changed path another q re-inserted under a new id does not fail the refresh', async () => {
      writeFileSync(join(root, 'a.js'), 'export const alpha = 22;\n');
      await refresh(interrupted(db, () => {
        other.run("DELETE FROM content WHERE rowid IN (SELECT id FROM files WHERE path = 'a.js')");
        other.run("DELETE FROM files WHERE path = 'a.js'");
        otherWrites('zz.js')();
        otherWrites('a.js')();
      }));
      assert.ok(rows(db).includes('a.js'));
      assert.ok(rows(db).includes('zz.js'), 'a row the refresh never planned to touch survives');
      assert.equal(db.all("SELECT c.body FROM files f JOIN content c ON c.rowid = f.id WHERE f.path = 'a.js'")[0].body, 'export const alpha = 22;\n');
    });
    other.close();
    db.close();
  }
} finally {
  rmSync(work, { recursive: true, force: true });
}

console.log(failed ? `code-index-race: ${failed} failed` : 'code-index-race: passed');
process.exit(failed ? 1 : 0);
