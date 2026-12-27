// build-wait.mjs — `builds --wait <file>` waits, once and in the foreground, until no build compiles that file (KIT-T1142).

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawn, spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { hostname, tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { capSeconds, waitForBuild } from './build-wait.mjs';
import { windowFor } from './write-window.mjs';
import { DEFAULT_TOOL_TIMEOUT_S, HARNESS_FOREGROUND_S, MAX_FOREGROUND_WAIT_S, TOOL_MARGIN_S } from './wait-limits.mjs';

const STATUS = fileURLToPath(new URL('./build-status.mjs', import.meta.url));
const slots = mkdtempSync(join(tmpdir(), 'bwait-slots-'));
const crate = join(mkdtempSync(join(tmpdir(), 'bwait-tree-')), 'crates', 'a');
mkdirSync(join(crate, 'src'), { recursive: true });
const file = join(crate, 'src', 'lib.rs').replace(/\\/g, '/');
writeFileSync(file, 'pub fn a() {}\n');
const SLOW_POLL_MS = 100;

const hold = (pid, extra = {}) => writeFileSync(join(slots, 'slot-1'), JSON.stringify({ pid, host: hostname(), label: `${crate}: cargo test -p a`, cwd: crate, jobs: 4, ts: new Date().toISOString(), scope: [crate], writer: 'S1|builder', phase: 'compiling', ...extra }));
const wait = (...args) => spawnSync(process.execPath, [STATUS, '--wait', file, '--poll', String(SLOW_POLL_MS), ...args], { encoding: 'utf8', env: { ...process.env, CLAUDE_KIT_BUILD_SLOT_DIR: slots } });
const clear = () => rmSync(join(slots, 'slot-1'), { force: true });

test('no live hold: returns at once, exit 0', () => {
  clear();
  const started = Date.now();
  const r = wait('--timeout', '30');
  assert.equal(r.status, 0, r.stderr);
  assert.match(r.stdout, /no build is compiling/);
  assert.ok(Date.now() - started < 10000, 'did not sit out the cap');
});

test('a hold of a dead process counts as no hold', () => {
  hold(2 ** 22 + 4321);
  assert.equal(wait('--timeout', '30').status, 0);
});

test('a build in its test phase no longer compiles the file: exit 0 at once', () => {
  hold(process.pid, { phase: 'running' });
  assert.equal(wait('--timeout', '30').status, 0);
});

test('a hold whose scope misses the file is not waited on', () => {
  hold(process.pid, { scope: [join(crate, '..', 'b')] });
  assert.equal(wait('--timeout', '30').status, 0);
});

test('past the cap: exit 2 naming the holder, its starter and how long it has held', () => {
  hold(process.pid);
  const started = Date.now();
  const r = wait('--timeout', '1');
  assert.equal(r.status, 2, r.stdout + r.stderr);
  assert.match(r.stdout, new RegExp(`pid ${process.pid}`));
  assert.match(r.stdout, /S1\|builder/);
  assert.match(r.stdout, /cargo test -p a/);
  assert.match(r.stdout, /still compiling after \d+s/);
  assert.ok(Date.now() - started < 10000);
});

test('returns 0 naming who held and for how long once the holding build ends', async () => {
  const child = spawn(process.execPath, ['-e', 'setTimeout(() => {}, 1500)'], { stdio: 'ignore' });
  hold(child.pid);
  const result = await new Promise((resolve) => {
    const proc = spawn(process.execPath, [STATUS, '--wait', file, '--poll', String(SLOW_POLL_MS), '--timeout', '30'], { env: { ...process.env, CLAUDE_KIT_BUILD_SLOT_DIR: slots } });
    let out = '';
    proc.stdout.on('data', (d) => { out += d; });
    proc.on('close', (code) => resolve({ code, out }));
  });
  assert.equal(result.code, 0, result.out);
  assert.match(result.out, new RegExp(`pid ${child.pid}`));
  assert.match(result.out, /S1\|builder/);
  assert.match(result.out, /stopped compiling after \d+s/);
});

const inSlots = async (fn) => {
  const saved = process.env.CLAUDE_KIT_BUILD_SLOT_DIR;
  process.env.CLAUDE_KIT_BUILD_SLOT_DIR = slots;
  try { return await fn(); } finally { if (saved === undefined) delete process.env.CLAUDE_KIT_BUILD_SLOT_DIR; else process.env.CLAUDE_KIT_BUILD_SLOT_DIR = saved; }
};
// It asked a minute ago: before any window the tests above left open, however slow the machine.
const ASKED_AGO_MS = 60_000;
const queued = (extra = {}) => ({ name: 'q1', label: `${crate}: cargo test -p a`, cwd: crate, jobs: 2, elastic: true, scope: [crate], writer: 'S1|builder', targetDir: '/t/a', ts: new Date(Date.now() - ASKED_AGO_MS).toISOString(), ...extra });
const FREE = { limits: () => ({ budget: 8 }), commitFree: () => Infinity };
const waitOn = (tickets, extra = {}) => inSlots(() => waitForBuild({ file, capS: 0.3, pollMs: 20, writer: 'S1|editor', read: () => [], tickets, ...FREE, ...extra }));

test('KIT-T2443: the edit window is open before the holds are read, so a build that asks later cannot slip in between', async () => {
  let open = null;
  const r = await waitOn(() => [], { read: () => { open ??= windowFor({ file }); return []; } });
  assert.equal(r.free, true);
  assert.equal(open?.writer, 'S1|editor');
});

test('KIT-T2443: a build that asked first and can start now is waited for, not raced', async () => {
  let polled = 0;
  const r = await waitOn(() => (++polled < 4 ? [queued()] : []));
  assert.equal(r.free, true);
  assert.equal(polled, 4);
  assert.match(r.holders[0].line, /queued before this wait.*cargo test -p a/);
  assert.equal((await waitOn(() => [queued()])).free, false, 'still first at the cap');
});

test('KIT-T2443: a queued build that asked later, misses the file, is the writer\'s own or cannot start yet is not waited for', async () => {
  const later = () => new Date(Date.now() + 60000).toISOString();
  const other = { name: 'slot-9', pid: 9, jobs: 2, phase: 'compiling', scope: [], targetDir: '/t/a' };
  assert.equal((await waitOn(() => [queued({ ts: later() })])).free, true);
  assert.equal((await waitOn(() => [queued({ scope: [join(crate, '..', 'b')] })])).free, true);
  assert.equal((await waitOn(() => [queued({ writer: 'S1|editor' })])).free, true);
  assert.equal((await waitOn(() => [queued()], { read: () => [other] })).free, true, 'the folder lock is held');
  assert.equal((await waitOn(() => [queued({ targetDir: '/t/b' })], { read: () => [{ ...other, jobs: 8 }] })).free, true, 'no core is free');
});

test('KIT-T2466: a build that starts while the wait reads the queue and the free memory is waited for, not called free', async () => {
  const started = { name: 'slot-1', pid: 7, jobs: 2, phase: 'compiling', scope: [crate], cwd: crate, label: `${crate}: cargo build --example bumper`, writer: 'S1|builder', ts: new Date().toISOString() };
  let holds = [];
  const during = { tickets: () => { holds = [started]; return []; } };
  const held = await waitOn(during.tickets, { read: () => holds });
  assert.equal(held.free, false);
  assert.match(held.holders[0].line, /pid 7, .*cargo build --example bumper/);
  let reads = 0;
  const freed = await waitOn(() => { if (!reads) holds = [started]; return []; }, { read: () => { reads += 1; if (reads > 3) holds = []; return holds; } });
  assert.equal(freed.free, true, 'free once that build has ended');
});

test('the cap never exceeds the harness window, and defaults to fit the default Bash call', () => {
  assert.equal(capSeconds({ timeout: '900', 'tool-timeout': '900' }), MAX_FOREGROUND_WAIT_S);
  assert.equal(capSeconds({ timeout: String(MAX_FOREGROUND_WAIT_S), 'tool-timeout': String(HARNESS_FOREGROUND_S) }), MAX_FOREGROUND_WAIT_S);
  assert.ok(capSeconds({}) <= DEFAULT_TOOL_TIMEOUT_S - TOOL_MARGIN_S);
});

// Last: its wait leaves a pending-edit window on the file, which the cases above must not inherit.
test('past the cap: exit 2 lists every crate the holding build compiles, not the asked one alone', () => {
  hold(process.pid, { scopeVia: { [crate]: 'a', [join(crate, '..', 'b')]: 'a -> b', [join(crate, '..', 'Cargo.toml')]: 'workspace root file of a' } });
  const r = wait('--timeout', '1');
  assert.equal(r.status, 2, r.stdout + r.stderr);
  assert.match(r.stdout, /crates that build compiles: a, b\. Send no edit into any of them/);
});

test.after(() => {
  rmSync(slots, { recursive: true, force: true });
});
