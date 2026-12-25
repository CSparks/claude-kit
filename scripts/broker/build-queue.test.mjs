// build-queue.test.mjs — builds in different target folders run side by side; builds that share one folder take turns
// without being charged for the wait, and `builds` says why each waits (KIT-T1789).

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { hostname, tmpdir } from 'node:os';
import { join } from 'node:path';
import { acquireBuildSlot } from './build-slot.mjs';
import { snapshot } from './build-slot-store.mjs';
import { formatSnapshot } from './build-status.mjs';
import { WIDTH_ENV } from './build-width.mjs';

const PROBES = { physicalCores: () => 10, commitFreeBytes: () => Infinity, gameRunning: () => false };
const BUDGET = 8;
const CARGO = 'cargo check -p game';
const POLL = 20;
const SMALL = 4;

function withDir(fn) {
  const dir = mkdtempSync(join(tmpdir(), 'build-queue-'));
  const saved = [process.env.CLAUDE_KIT_BUILD_SLOT_DIR, process.env.CLAUDE_KIT_BUILD_BUDGET_FILE, process.env[WIDTH_ENV]];
  process.env.CLAUDE_KIT_BUILD_SLOT_DIR = dir;
  process.env.CLAUDE_KIT_BUILD_BUDGET_FILE = join(dir, 'no-budget.json');
  delete process.env[WIDTH_ENV];
  try { return fn(dir); } finally {
    ['CLAUDE_KIT_BUILD_SLOT_DIR', 'CLAUDE_KIT_BUILD_BUDGET_FILE', WIDTH_ENV].forEach((k, i) => { if (saved[i] === undefined) delete process.env[k]; else process.env[k] = saved[i]; });
    rmSync(dir, { recursive: true, force: true });
  }
}

const polls = (n) => { let left = n; return () => left-- <= 0; };
const acquire = (targetDir, extra = {}) => acquireBuildSlot(CARGO, { jobs: SMALL, elastic: true, probes: PROBES, pollMs: POLL, meta: { targetDir }, ...extra });

test('builds in different target folders run side by side', () => withDir(() => {
  const a = acquire('/t/a', { label: 'a' });
  const b = acquire('/t/b', { label: 'b' });
  assert.deepEqual([a.cancelled, b.cancelled, a.granted, b.granted], [false, false, SMALL, SMALL]);
  a.release();
  b.release();
}));

test('a build in a folder another build compiles in waits although cores are free, and starts when that build ends', () => withDir(() => {
  const a = acquire('/t/a', { label: 'a' });
  const b = acquire('/t/a', { label: 'b', shouldCancel: polls(3) });
  assert.equal(b.cancelled, true, 'the folder lock is held, so the second build takes turns');
  a.release();
  const c = acquire('/t/a', { label: 'c' });
  assert.equal(c.cancelled, false);
  c.release();
}));

test('a folder path differing in case or slashes is the same folder', () => withDir(() => {
  const a = acquire('D:\\dev\\game\\target', { label: 'a' });
  const b = acquire('d:/dev/game/target/', { label: 'b', shouldCancel: polls(2) });
  assert.equal(b.cancelled, true);
  a.release();
}));

test('a holder that has reached its test run no longer holds the folder lock', () => withDir(() => {
  const a = acquire('/t/a', { label: 'a' });
  a.update({ phase: 'running', jobs: 2 });
  const b = acquire('/t/a', { label: 'b' });
  assert.equal(b.cancelled, false);
  a.release();
  b.release();
}));

test('a build waiting for a folder lock does not hold up a build of another folder behind it', () => withDir((dir) => {
  const a = acquire('/t/a', { label: 'a' });
  const queue = join(dir, 'queue');
  mkdirSync(queue, { recursive: true });
  writeFileSync(join(queue, '000000000000001-older'), JSON.stringify({ pid: process.pid, host: hostname(), label: 'locked', jobs: SMALL, elastic: true, targetDir: '/t/a', ts: new Date().toISOString() }));
  const c = acquire('/t/b', { label: 'c', shouldCancel: polls(3) });
  assert.equal(c.cancelled, false, 'the older ticket waits for the lock, so it cannot go ahead of c');
  a.release();
  c.release();
}));

test('KIT-T1804: builds of one folder start in the order they came: a small later one never passes a large earlier one', () => withDir((dir) => {
  const other = acquire('/t/other', { label: 'other folder' });
  const queue = join(dir, 'queue');
  mkdirSync(queue, { recursive: true });
  writeFileSync(join(queue, `${String(Date.now() - POLL * 5).padStart(15, '0')}-big`), JSON.stringify({ pid: process.pid, host: hostname(), label: 'big, earlier', jobs: BUDGET, elastic: false, targetDir: '/t/a', ts: new Date().toISOString() }));
  const small = acquire('/t/a', { label: 'small, later', shouldCancel: polls(3) });
  assert.equal(small.cancelled, true, 'the earlier build of the same folder is still waiting for its cores');
  const aside = acquire('/t/b', { label: 'another folder', shouldCancel: polls(3) });
  assert.equal(aside.cancelled, false, 'neither of them holds up a build of another folder');
  aside.release();
  other.release();
}));

test('KIT-T2339: a check starts ahead of an earlier queued test of its folder', () => withDir((dir) => {
  const queue = join(dir, 'queue');
  mkdirSync(queue, { recursive: true });
  writeFileSync(join(queue, `${String(Date.now() - POLL * 5).padStart(15, '0')}-test`), JSON.stringify({ pid: process.pid, host: hostname(), label: 'queued test', jobs: SMALL, elastic: true, targetDir: '/t/a', kind: 'test', ts: new Date().toISOString() }));
  const build = acquire('/t/a', { label: 'a build', shouldCancel: polls(3) });
  assert.equal(build.cancelled, true, 'control: a build keeps its place behind the test');
  const check = acquire('/t/a', { label: 'a check', shouldCancel: polls(3), meta: { targetDir: '/t/a', kind: 'check' } });
  assert.equal(check.cancelled, false);
  check.release();
}));

test('the full switch restores the old behaviour: same folder, free cores, no wait', () => withDir(() => {
  process.env[WIDTH_ENV] = 'full';
  const a = acquire('/t/a', { label: 'a' });
  const b = acquire('/t/a', { label: 'b' });
  assert.equal(b.cancelled, false);
  a.release();
  b.release();
}));

test('builds says why each build waits: the folder lock and its holder, or the cores', () => withDir((dir) => {
  const a = acquireBuildSlot(CARGO, { jobs: BUDGET, probes: PROBES, label: 'D:\\dev\\game: cargo check', meta: { targetDir: '/t/a' } });
  const queue = join(dir, 'queue');
  mkdirSync(queue, { recursive: true });
  const ticket = (name, rec) => writeFileSync(join(queue, name), JSON.stringify({ pid: process.pid, host: hostname(), elastic: true, ts: new Date().toISOString(), ...rec }));
  ticket('000000000000002-lock', { label: 'same folder', jobs: SMALL, targetDir: '/t/a' });
  ticket('000000000000003-cores', { label: 'other folder', jobs: SMALL, targetDir: '/t/b' });
  const snap = snapshot(PROBES);
  const reasons = Object.fromEntries(snap.waiting.map((w) => [w.label, w.reason]));
  assert.match(reasons['same folder'], /folder lock held by pid \d+ \(D:\\dev\\game: cargo check\)/);
  assert.match(reasons['other folder'], /cores: wants 4, 0 free/);
  const text = formatSnapshot(snap);
  assert.match(text, /same folder\s+-- waits for the folder lock/);
  assert.match(text, /other folder\s+-- waits for cores/);
  a.release();
}));
