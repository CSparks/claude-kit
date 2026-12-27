#!/usr/bin/env node
// q code ends within its time limits and says so (KIT-T2064): a search whose matching passes the query limit stops
// with a STOPPED line instead of running on, and a resident server that has not answered within the wait limit is
// left, the query answered in-process with a note on stderr, instead of a call that hangs behind other sessions.
// Run: node scripts/q-time-limit.test.mjs

import { execFileSync, spawn } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:net';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import assert from 'node:assert/strict';

let pass = 0;
let fail = 0;
async function test(name, fn) {
  try { await fn(); pass++; console.log(`  ok    ${name}`); } catch (e) { fail++; console.log(`  FAIL  ${name}\n        ${e.message}`); }
}

const Q = join(import.meta.dirname, 'q.mjs');
const CALL_LIMIT_MS = 60_000;
const SERVER_WAIT_MS = 300;
const cache = mkdtempSync(join(tmpdir(), 'qt-cache-'));
const repo = mkdtempSync(join(tmpdir(), 'qt-repo-'));
process.env.CLAUDE_KIT_CODE_INDEX_DIR = cache;
const { endpoint } = await import('./q-server-proto.mjs');
const env = { ...process.env, CLAUDE_KIT_CODE_INDEX_DIR: cache, CLAUDE_KIT_BUG_STORE: 'off' };
const put = (rel, text) => { mkdirSync(dirname(join(repo, rel)), { recursive: true }); writeFileSync(join(repo, rel), text); };
put('src/lib.rs', 'pub fn spawn_camp() {}\npub fn despawn_camp() {}\n');
put('src/camp.rs', 'pub struct Camp;\n');
execFileSync('git', ['init', '-q'], { cwd: repo });
execFileSync('git', ['add', '-A'], { cwd: repo });

// A q call that never blocks this process, so a server it holds open can still accept: { code, out, err, killed }.
const q = (args, extra = {}) => new Promise((resolveRun) => {
  const child = spawn(process.execPath, [Q, ...args, '--root', repo], { cwd: repo, env: { ...env, ...extra } });
  let out = '';
  let err = '';
  child.stdout.on('data', (d) => { out += d; });
  child.stderr.on('data', (d) => { err += d; });
  const timer = setTimeout(() => child.kill(), CALL_LIMIT_MS);
  child.on('close', (code, signal) => { clearTimeout(timer); resolveRun({ code, out, err, killed: signal !== null }); });
});

try {
  await test('a search that passes the query limit stops with a STOPPED line, never "no hits"', async () => {
    const r = await q(['code', 'fn (spawn|despawn)_camp', '--regex'], { CLAUDE_KIT_Q_SERVER: 'off', CLAUDE_KIT_Q_BUDGET_MS: '0' });
    assert.equal(r.killed, false, 'q ended by itself');
    assert.match(r.out, /STOPPED at the 0 s query limit/);
    assert.doesNotMatch(r.out, /No hits/);
  });

  await test('control: within the limit the same search answers with its hits and no STOPPED line', async () => {
    const r = await q(['code', 'fn (spawn|despawn)_camp', '--regex'], { CLAUDE_KIT_Q_SERVER: 'off' });
    assert.match(r.out, /src\/lib\.rs:1/);
    assert.doesNotMatch(r.out, /STOPPED/);
  });

  put('src/surface.rs', `#[derive(Clone)]\n${'/// a line of the surface\n'.repeat(60)}pub struct Surface;\n`);
  const RUNAWAY = ['code', 'derive.*\\n(///.*\\n)*pub enum Surface', '-U'];

  await test('one match that never ends is cut off at the limit, and the answer names the file', async () => {
    const began = Date.now();
    const r = await q(RUNAWAY, { CLAUDE_KIT_Q_SERVER: 'off', CLAUDE_KIT_Q_BUDGET_MS: '1500' });
    assert.equal(r.killed, false, 'q ended by itself');
    assert.ok(Date.now() - began < CALL_LIMIT_MS / 2, 'well before the call limit');
    assert.match(r.out, /STOPPED at the 1\.5 s query limit after \d+ of \d+ candidate files \(still matching in src\/surface\.rs\)/);
  });

  await test('the resident server hands a runaway search back and answers the next caller', async () => {
    const { serverReply, serverStats, startServer, stopServer } = await import('./q-client.mjs');
    process.env.CLAUDE_KIT_Q_HAND_BACK_MS = '500';
    startServer();
    try {
      for (let i = 0; i < 100 && !(await serverStats()); i++) await new Promise((r) => setTimeout(r, 100));
      const [runaway, next] = await Promise.all([serverReply(RUNAWAY, repo), serverReply(['code', 'spawn_camp'], repo)]);
      assert.deepEqual(runaway, { fallback: true });
      assert.ok(next.rows?.some((row) => row.loc === 'src/lib.rs:1'), JSON.stringify(next));
    } finally {
      await stopServer();
      delete process.env.CLAUDE_KIT_Q_HAND_BACK_MS;
    }
  });

  await test('a server stuck in one request is ended by its watch', async () => {
    const stuck = `import { watchRequests } from ${JSON.stringify(new URL('./q-server-watch.mjs', import.meta.url).href)};
      const watch = watchRequests(500); watch.began(); setTimeout(() => { for (;;); }, 200);`;
    const child = spawn(process.execPath, ['--input-type=module', '-e', stuck], { stdio: 'ignore' });
    const ended = await new Promise((done) => {
      const timer = setTimeout(() => { child.kill(); done(false); }, CALL_LIMIT_MS / 2);
      child.on('exit', () => { clearTimeout(timer); done(true); });
    });
    assert.ok(ended, 'it ended by itself');
  });

  await test('an index another q holds for writing is answered from as it stands, with a note naming it, never "database is locked" or "No hits"', async () => {
    const off = { CLAUDE_KIT_Q_SERVER: 'off', CLAUDE_KIT_Q_LOCK_TIMEOUT_MS: String(SERVER_WAIT_MS) };
    await q(['code', 'spawn_camp'], off);
    put('src/lib.rs', 'pub fn spawn_camp() {}\npub fn despawn_camp() {}\npub fn zz_busy_token() {}\n');
    const { indexDbPath } = await import('./code-index.mjs');
    const { resolveEngine } = await import('./db-engine.mjs');
    const writer = (await resolveEngine())(indexDbPath(repo));
    writer.exec('BEGIN IMMEDIATE');
    writer.run("INSERT OR REPLACE INTO meta (key, value) VALUES ('test-writer', 'held')");
    try {
      const r = await q(['code', 'spawn_camp'], off);
      assert.equal(r.killed, false, 'q ended by itself');
      assert.doesNotMatch(r.err + r.out, /database is locked/);
      assert.match(r.out, /src\/lib\.rs:1/, 'answered from the index as it stands');
      assert.match(r.out, /index .* is being written by another q/);
      const none = await q(['code', 'zz_no_such_token_anywhere'], off);
      assert.doesNotMatch(none.out, /No hits/, 'a busy index never claims no hits');
      assert.match(none.out, /being written by another q/);
    } finally {
      writer.exec('ROLLBACK');
      writer.close();
    }
  });

  await test('a server that never answers is left after the wait limit; q answers here and says why', async () => {
    const silent = createServer((sock) => { sock.on('data', () => {}); sock.on('error', () => {}); });
    await new Promise((up) => silent.listen(endpoint(), up));
    try {
      const r = await q(['code', 'spawn_camp'], { CLAUDE_KIT_Q_SERVER_WAIT_MS: String(SERVER_WAIT_MS) });
      assert.equal(r.killed, false, 'q did not hang on the silent server');
      assert.match(r.out, /src\/lib\.rs:1/);
      assert.match(r.err, /no answer from the q server in 0\.3 s/);
    } finally {
      silent.close();
    }
  });
} finally {
  rmSync(repo, { recursive: true, force: true });
  rmSync(cache, { recursive: true, force: true });
}

console.log(`\nq-time-limit: ${pass} passed, ${fail} failed`);
process.exit(fail ? 1 : 0);
