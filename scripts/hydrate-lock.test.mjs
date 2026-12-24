#!/usr/bin/env node
// Tests for the cache writer under SQLite lock contention (KIT-T2251): hydrate waits out another
// process's write lock, takes no write lock when nothing changed, and never discards a cache it
// could not read because of a lock. The lock holder is a separate process.

import { mkdtempSync, mkdirSync, writeFileSync, rmSync } from 'node:fs';
import { join } from 'node:path';
import { tmpdir } from 'node:os';
import { spawn } from 'node:child_process';
import assert from 'node:assert/strict';
import { hydrate } from './hydrate-db.mjs';
import { resolveEngine } from './db-engine.mjs';

const HOLD_MS = 1500;
const LONG_HOLD_MS = 4000;
const SHORT_WAIT_MS = 100;
const WRITE_LOCK = "db.exec('BEGIN IMMEDIATE');";
const READ_AND_WRITE_LOCK = "db.exec('PRAGMA locking_mode = EXCLUSIVE'); db.exec('BEGIN IMMEDIATE'); db.exec(\"UPDATE meta SET value = value\");";

let pass = 0;
let fail = 0;
async function test(name, fn) {
  try { await fn(); pass++; console.log(`  ok    ${name}`); } catch (e) { fail++; console.log(`  FAIL  ${name}\n        ${e.message}`); }
}

if (!(await resolveEngine())) {
  console.log('hydrate-lock.test: no SQLite engine — skipped');
  process.exit(0);
}

const tmp = mkdtempSync(join(tmpdir(), 'kit-hlock-'));
const root = join(tmp, 'proj');
const dbPath = join(tmp, '.cache', 'workflow.db');
const ticketFile = join(root, '.ai', 'tickets', 'HLK-T001-x.md');
mkdirSync(join(root, '.ai', 'tickets'), { recursive: true });
writeFileSync(join(root, '.ai', 'config.yml'), 'ids:\n  key: "HLK"\n  pad: 3\n');

/** Rewrite the ticket with a title of its own, so the next hydrate must replace its rows. */
let revision = 0;
function editTicket() {
  revision++;
  writeFileSync(ticketFile, `---\nid: HLK-T001\ntitle: lockword ${'x'.repeat(revision)}\ntype: bug\nstatus: todo\npriority: high\n---\n## Description\nwidget\n`);
}
editTicket();
assert.ok((await hydrate({ root, dbPath })).ok, 'fixture hydrates');

/** Start a process holding a lock for holdMs; resolves to { exited } once the lock is taken. */
function holdLock(holdMs, statements = WRITE_LOCK) {
  const script = `const { DatabaseSync } = require('node:sqlite'); const db = new DatabaseSync(process.argv[1]); ${statements} process.stdout.write('locked\\n'); setTimeout(() => { db.exec('COMMIT'); db.close(); }, ${holdMs});`;
  const child = spawn(process.execPath, ['-e', script, dbPath], { stdio: ['ignore', 'pipe', 'inherit'] });
  const exited = new Promise((r) => child.on('exit', r));
  return new Promise((resolve) => child.stdout.once('data', () => resolve({ exited })));
}

await test('hydrate with a changed file waits for another process to release the write lock', async () => {
  editTicket();
  const { exited } = await holdLock(HOLD_MS);
  try {
    const r = await hydrate({ root, dbPath });
    assert.equal(r.ok, true);
    assert.equal(r.reparsed, 1);
  } finally { await exited; }
});

await test('hydrate with nothing changed does not wait for the write lock', async () => {
  await hydrate({ root, dbPath });
  const { exited } = await holdLock(HOLD_MS);
  try {
    const r = await hydrate({ root, dbPath, lockWaitMs: 0 });
    assert.equal(r.reparsed, 0);
    assert.equal(r.items, 1);
  } finally { await exited; }
});

await test('hydrate gives up with the lock error once its wait is spent', async () => {
  editTicket();
  const { exited } = await holdLock(HOLD_MS);
  try {
    await assert.rejects(hydrate({ root, dbPath, lockWaitMs: SHORT_WAIT_MS }), /database is locked/);
  } finally { await exited; }
});

await test('a cache locked against reads is reported as locked, never discarded and rebuilt', async () => {
  const { exited } = await holdLock(LONG_HOLD_MS, READ_AND_WRITE_LOCK);
  try {
    await assert.rejects(hydrate({ root, dbPath, lockWaitMs: SHORT_WAIT_MS }), /database is locked/);
  } finally { await exited; }
  assert.equal((await hydrate({ root, dbPath })).fresh, false);
});

rmSync(tmp, { recursive: true, force: true });
console.log(`\n${pass} passed, ${fail} failed`);
process.exit(fail ? 1 : 0);
