// item-front.test.mjs — the frontmatter table, and an older kit version working on the same database in turn.
//
// The older version is the kit's scripts as committed at OLDER, taken from git into the temp folder: it knows no table.

import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, renameSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { frontFields } from './item-front.mjs';

const OLDER = 'b6c74b07'; // it knows no `amends` link either
const KIT = dirname(dirname(fileURLToPath(import.meta.url)));
const home = mkdtempSync(join(tmpdir(), 'kit-item-front-'));
const root = join(home, 'project');
const dbPath = join(home, 'kit-test.sqlite');
process.env.CLAUDE_KIT_REGISTRY = join(home, 'registry.json');
delete process.env.CLAUDE_KIT_DB;

const older = join(home, 'older');
mkdirSync(older);
execFileSync('git', ['-C', KIT, 'archive', '--format=tar', '-o', join(home, 'older.tar'), OLDER, 'scripts', 'hooks', 'package.json']);
execFileSync('tar', ['-xf', '../older.tar'], { cwd: older });

const { hydrate } = await import('./hydrate-db.mjs');
const { hydrate: hydrateOlder } = await import(pathToFileURL(join(older, 'scripts', 'hydrate-db.mjs')));
const { fill } = await import('./hydrate-fill.mjs');
const { resolveEngine } = await import('./db-engine.mjs');
const open = await resolveEngine();

const write = (rel, text) => {
  const file = join(root, '.ai', rel);
  mkdirSync(dirname(file), { recursive: true });
  writeFileSync(file, text);
  return file;
};
const ask = (sql, ...params) => {
  const db = open(dbPath);
  try { return db.all(sql, params); } finally { db.close(); }
};
// What a reader may use: a row whose stamp is the one the file was last read at.
const held = (relpath) => {
  const [row] = ask(
    `SELECT f.fields FROM source_files s JOIN item_front f ON f.scope = s.scope AND f.relpath = s.relpath
       AND f.mtime = s.mtime AND f.size = s.size WHERE s.relpath = ?`, relpath);
  return row && JSON.parse(row.fields);
};
const newer = (options = {}) => hydrate({ root, dbPath, ...options });
const elder = (options = {}) => hydrateOlder({ root, dbPath, ...options });

// The block's own keys, comments and one quote at either end dropped, a key with no value kept apart from an absent one.
assert.deepEqual(
  frontFields('id: ZZ-D1\ntitle: a\r\nstanding: true   # always\npaths: src/a/*, "b"\nimplemented_by:\nscope: "roads"\n  nested: no'),
  { id: 'ZZ-D1', standing: 'true', paths: 'src/a/*, "b', implemented_by: '', scope: 'roads' },
);

const decision = (extra) => `---\nid: ZZ-D1\ntitle: keep one parser\n${extra}---\nbody\n`;
write('config.yml', 'ids:\n  key: ZZ\n');
const one = write('decisions/ZZ-D1-a.md', decision('standing: true\namends: ZZ-D9#2\n'));
const two = write('tickets/ZZ-T1-a.md', '---\nid: ZZ-T1\ntitle: t\nstatus: todo\nsigned_by: ZZ-D1\n---\n');

const catchUp = () => fill({ dbPath, sources: [{ root, aiDir: join(root, '.ai') }] });
const amends = () => ask("SELECT to_id FROM links WHERE rel = 'amends'").map((r) => r.to_id);

// The older version builds the database. The newer one's ordinary sync, which a caller waits for, reads nothing; the
// background one adds the table and reads each file once, a link the older version does not know included.
assert.equal(await catchUp(), 0, 'no database, none built');
assert.equal((await elder()).fresh, true);
const db = open(dbPath);
db.run("INSERT INTO meta (key, value) VALUES ('mark', 'never rebuilt')");
db.close();
const never = (done, what) => {
  assert.equal(done.fresh, false, what);
  assert.equal(ask("SELECT value FROM meta WHERE key = 'mark'")[0]?.value, 'never rebuilt', what);
  assert.equal(ask("SELECT value FROM meta WHERE key = 'schema_version'")[0].value, '6', what);
};
let done = await newer();
never(done, 'the first sync of the newer version');
assert.equal(done.reparsed, 0);
assert.deepEqual(amends(), []);
assert.equal(await catchUp(), 2);
assert.equal(await catchUp(), 0, 'once');
assert.deepEqual(amends(), ['ZZ-D9#2']);
assert.equal(held('decisions/ZZ-D1-a.md').standing, 'true');
assert.equal(held('tickets/ZZ-T1-a.md').signed_by, 'ZZ-D1');
done = await newer();
assert.equal(done.reparsed, 0, 'nothing changed, nothing read');

// The older version sees nothing to do, then refreshes an edit: its items are new and the old fields count as not read.
done = await elder();
never(done, 'the older version after the newer');
assert.equal(done.reparsed, 0);
writeFileSync(one, decision('standing: false\nscope: roads and rails\n'));
never(await elder(), 'the older version reads an edit');
assert.equal(held('decisions/ZZ-D1-a.md'), undefined, 'never the old fields');
assert.equal(held('tickets/ZZ-T1-a.md').signed_by, 'ZZ-D1', 'an untouched file keeps its fields');

// The newer one reads that file again, whole or by name, and the older one has nothing to undo.
done = await newer({ files: [one] });
never(done, 'the newer version by name');
assert.equal(done.reparsed, 1);
assert.deepEqual(held('decisions/ZZ-D1-a.md'), { id: 'ZZ-D1', standing: 'false', scope: 'roads and rails' });
assert.equal((await elder()).reparsed, 0);
writeFileSync(two, '---\nid: ZZ-T1\ntitle: t\nstatus: done\n---\n');
await elder();
assert.equal(held('tickets/ZZ-T1-a.md'), undefined);
assert.equal(await catchUp(), 1);
assert.equal(held('tickets/ZZ-T1-a.md').signed_by, undefined);
assert.equal(ask("SELECT count(*) n FROM items_fts WHERE id = 'ZZ-T1'")[0].n, 1, 'one item, one search row');

// A file the older version archived or dropped leaves no row behind once the newer one has compared.
const moved = join(root, '.ai', 'tickets', 'archive', 'ZZ-T1-a.md');
mkdirSync(dirname(moved));
renameSync(two, moved);
await elder();
await catchUp();
assert.equal(held('tickets/archive/ZZ-T1-a.md').status, 'done');
assert.deepEqual(ask('SELECT relpath FROM item_front ORDER BY relpath').map((r) => r.relpath), ['decisions/ZZ-D1-a.md', 'tickets/archive/ZZ-T1-a.md']);
rmSync(moved);
await newer();
assert.equal(ask('SELECT count(*) n FROM item_front')[0].n, 1);
never(await elder(), 'at the end');

rmSync(home, { recursive: true, force: true });
console.log('item-front: an older and a newer kit version share one database');
