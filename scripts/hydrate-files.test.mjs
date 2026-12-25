// hydrate-files.test.mjs — the database's one place per machine, and the refresh of named store files only.

import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { closeSync, existsSync, mkdirSync, mkdtempSync, openSync, renameSync, rmSync, writeFileSync, writeSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';

const home = mkdtempSync(join(tmpdir(), 'kit-hydrate-files-'));
const project = join(home, 'project');
const registry = join(home, 'registry.json');
process.env.CLAUDE_KIT_REGISTRY = registry;
delete process.env.CLAUDE_KIT_DB;

const { defaultDbPath, hydrate, FAILED_MARK } = await import('./hydrate-db.mjs');
const { resolveEngine } = await import('./db-engine.mjs');

const write = (rel, text) => {
  const file = join(project, '.ai', rel);
  mkdirSync(dirname(file), { recursive: true });
  writeFileSync(file, text);
  return file;
};
const ticket = (id, status) => `---\nid: ${id}\nstatus: ${status}\ntitle: ${id}\n---\n`;

process.env.CLAUDE_PLUGIN_ROOT = join(home, 'somewhere-else');
assert.equal(defaultDbPath(), join(home, 'claude-kit-cache', 'workflow.db'), 'beside the registry, whatever the install folder');

write('config.yml', 'ids:\n  key: ZZ\n');
writeFileSync(registry, JSON.stringify({ projects: { zz: project } }));
const one = write('tickets/ZZ-T1-a.md', ticket('ZZ-T1', 'todo'));
assert.ok((await hydrate()).ok);

const open = await resolveEngine();
const statuses = () => {
  const db = open(defaultDbPath(), { readOnly: true });
  try {
    return db.all("SELECT id, status, file FROM items WHERE scope = 'ZZ' ORDER BY id").map((r) => `${r.id} ${r.status} ${r.file}`);
  } finally {
    db.close();
  }
};

// Only the named files are compared: the unnamed new one stays unread.
writeFileSync(one, ticket('ZZ-T1', 'review'));
const two = write('tickets/ZZ-T2-b.md', ticket('ZZ-T2', 'todo'));
let done = await hydrate({ files: [one, join(project, '.ai', 'tickets', 'INDEX.md'), join(home, 'outside.md')] });
assert.equal(done.reparsed, 1);
assert.deepEqual(statuses(), ['ZZ-T1 review tickets/ZZ-T1-a.md']);

// Unchanged files cost no write; a file moved to the archive is one item in its new place; a deleted one is gone.
assert.equal((await hydrate({ files: [one] })).reparsed, 0);
mkdirSync(join(project, '.ai', 'tickets', 'archive'));
const moved = join(project, '.ai', 'tickets', 'archive', 'ZZ-T1-a.md');
renameSync(one, moved);
done = await hydrate({ files: [one, moved, two] });
assert.deepEqual(statuses(), ['ZZ-T1 review tickets/archive/ZZ-T1-a.md', 'ZZ-T2 todo tickets/ZZ-T2-b.md']);
rmSync(two);
assert.equal((await hydrate({ files: [two] })).deleted, 1);
assert.deepEqual(statuses(), ['ZZ-T1 review tickets/archive/ZZ-T1-a.md']);

// A decision's `amends:` is a link beside its `supersedes`, the field's text as written; a later edit replaces both.
const amending = (value) => `---\nid: ZZ-D2\ntitle: one clause\nsupersedes: \namends: ${value}\n---\n`;
const decision = write('decisions/ZZ-D2-clause.md', amending('ZZ-D1#1 ZZ-D3'));
const edges = () => {
  const db = open(defaultDbPath(), { readOnly: true });
  try {
    return db.all("SELECT rel, to_id FROM links WHERE from_id = 'ZZ-D2'").map((r) => `${r.rel} ${r.to_id}`);
  } finally {
    db.close();
  }
};
await hydrate({ files: [decision] });
assert.deepEqual(edges(), ['amends ZZ-D1#1 ZZ-D3']);
writeFileSync(decision, amending(''));
await hydrate({ files: [decision] });
assert.deepEqual(edges(), []);

// A copy of a ticket takes its item; once the copy is deleted or has an id of its own, the ticket has it back.
const copy = write('tickets/ZZ-T1-a - Copy.md', ticket('ZZ-T1', 'doing'));
await hydrate({ files: [copy] });
assert.deepEqual(statuses().filter((s) => s.startsWith('ZZ-T1 ')), ['ZZ-T1 doing tickets/ZZ-T1-a - Copy.md']);
assert.equal((await hydrate()).reparsed, 0, 'two files of one id do not take turns');
rmSync(copy);
await hydrate({ files: [copy] });
assert.deepEqual(statuses().filter((s) => s.startsWith('ZZ-T1 ')), ['ZZ-T1 review tickets/archive/ZZ-T1-a.md']);
write('tickets/ZZ-T1-a - Copy.md', ticket('ZZ-T1', 'doing'));
await hydrate({ files: [copy] });
writeFileSync(copy, ticket('ZZ-T7', 'todo'));
await hydrate({ files: [copy] });
assert.deepEqual(statuses().filter((s) => /^ZZ-T[17] /.test(s)), ['ZZ-T1 review tickets/archive/ZZ-T1-a.md', 'ZZ-T7 todo tickets/ZZ-T1-a - Copy.md']);

// A database with a damaged page is built anew from the files.
const before = statuses();
const db = open(defaultDbPath());
db.exec('PRAGMA wal_checkpoint(TRUNCATE)');
const [{ page_size: pageSize }] = db.all('PRAGMA page_size');
const [{ rootpage }] = db.all("SELECT rootpage FROM sqlite_master WHERE name = 'items'");
db.close();
const raw = openSync(defaultDbPath(), 'r+');
writeSync(raw, Buffer.alloc(pageSize, 0xff), 0, pageSize, (rootpage - 1) * pageSize);
closeSync(raw);
assert.throws(statuses, /malformed/);
writeFileSync(copy, ticket('ZZ-T7', 'todo') + '\nmore\n');
assert.ok((await hydrate({ files: [copy] })).ok);
assert.deepEqual(statuses(), before);

// Without an engine nothing is refreshed, and the one who asked for these files is told so by the exit code.
const without = (args) => spawnSync(process.execPath, ['--no-experimental-sqlite', join(import.meta.dirname, 'hydrate-db.mjs'), ...args], { input: copy, encoding: 'utf8', timeout: 20_000 });
if (/no SQLite engine/.test(without([]).stderr)) {
  assert.deepEqual([[], ['--files'], ['--db', defaultDbPath()]].map((args) => without(args).status), [0, 1, 1]);
}

// A sync that fails leaves a mark beside the database.
const held = open(defaultDbPath());
held.exec('BEGIN IMMEDIATE');
writeFileSync(moved, ticket('ZZ-T1', 'done'));
await assert.rejects(hydrate({ files: [moved], lockWaitMs: 0 }), /database is locked/);
held.exec('ROLLBACK');
held.close();
assert.ok(existsSync(join(dirname(defaultDbPath()), FAILED_MARK)));

rmSync(home, { recursive: true, force: true });
console.log('hydrate-files: all checks passed');
