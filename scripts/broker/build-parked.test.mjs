// build-parked.test.mjs — the queue never stalls with nothing building (KIT-T1852): a build waiting for another writer's edit window
// to close is parked and holds nobody up, a want above the budget counts as the budget, and a process that is gone holds no place
// and no folder lock.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { hostname, tmpdir } from 'node:os';
import { join } from 'node:path';
import { acquireBuildSlot } from './build-slot.mjs';
import { SLOT_PREFIX, snapshot } from './build-slot-store.mjs';
import { formatSnapshot } from './build-status.mjs';
import { startGate } from './build-window-gate.mjs';
import { WIDTH_ENV } from './build-width.mjs';
import { closeWindow, KIND, openWindow, settleWindows } from './write-window.mjs';

const PROBES = { physicalCores: () => 10, commitFreeBytes: () => Infinity, gameRunning: () => false };
const BUDGET = 8;
const CARGO = 'cargo check -p game';
const POLL = 20;
const SMALL = 4;
const OVER_BUDGET = 32;
const WINDOW_S = 60;
const WRITER = 'the-build-writer';
const OTHER = 'another-writer';

function withDir(fn) {
  const dir = mkdtempSync(join(tmpdir(), 'build-parked-'));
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

function ticket(dir, name, rec) {
  const queue = join(dir, 'queue');
  mkdirSync(queue, { recursive: true });
  writeFileSync(join(queue, name), JSON.stringify({ pid: process.pid, host: hostname(), elastic: true, ts: new Date().toISOString(), ...rec }));
}

const olderName = (suffix) => `${String(Date.now() - POLL * 5).padStart(15, '0')}-${suffix}`;
const deadPid = () => spawnSync(process.execPath, ['-e', '']).pid;

function windowOver(dir) {
  const file = join(dir, 'crate', 'src', 'eye.rs');
  openWindow({ file, writer: OTHER, seconds: WINDOW_S, kind: KIND.FREE });
  return { file, scope: [join(dir, 'crate')] };
}

test('a build parked for another writer\'s edit holds up no build behind it, in any folder', () => withDir((dir) => {
  const { scope } = windowOver(dir);
  ticket(dir, olderName('parked'), { pid: process.pid, label: 'parked head', jobs: BUDGET, elastic: false, targetDir: '/t/a', scope, writer: WRITER });
  const other = acquire('/t/b', { label: 'another folder', shouldCancel: polls(3) });
  assert.equal(other.cancelled, false, 'the head is parked, so the build of another folder starts on the free cores');
  other.release();
  const same = acquire('/t/a', { label: 'same folder', shouldCancel: polls(3) });
  assert.equal(same.cancelled, false, 'a build of the parked build\'s folder is not held behind it either');
  same.release();
}));

test('a parked build starts once the window closes, says so once, and keeps polling meanwhile', () => withDir((dir) => {
  const { file, scope } = windowOver(dir);
  let calls = 0;
  const told = [];
  const slot = acquire('/t/a', {
    label: 'parked', meta: { targetDir: '/t/a', scope, writer: WRITER }, onParked: (w) => told.push(w.writer),
    shouldCancel: () => { if (++calls === 3) closeWindow({ file, writer: OTHER }); return calls > 40; },
  });
  assert.equal(slot.cancelled, false);
  assert.equal(slot.granted, SMALL);
  assert.ok(calls >= 3, 'it polled while parked');
  assert.deepEqual(told, [OTHER]);
  slot.release();
}));

test('a wait that opens its window while the build takes its hold wins: the build gives the hold back and parks (KIT-T2443)', () => withDir((dir) => {
  const file = join(dir, 'crate', 'src', 'eye.rs');
  const meta = { targetDir: '/t/a', scope: [join(dir, 'crate')], writer: WRITER };
  let taken = 0;
  const begun = Date.now() - 1000;
  const probes = { ...PROBES, holdTaken: () => { if (taken++ === 0) openWindow({ file, writer: OTHER, seconds: WINDOW_S, kind: KIND.REFUSED, now: begun }); } };
  const told = [];
  const slot = acquire('/t/a', { label: 'racing', meta, probes, onParked: (w) => told.push(w.writer), shouldCancel: polls(3) });
  assert.equal(slot.cancelled, true, 'it parks behind the edit that began first');
  assert.deepEqual(told, [OTHER]);
  assert.equal(readdirSync(dir).filter((n) => n.startsWith(SLOT_PREFIX)).length, 0, 'no hold is left to refuse the edit');
  closeWindow({ file, writer: OTHER });
  const next = acquire('/t/a', { label: 'racing', meta, probes, shouldCancel: polls(3) });
  assert.equal(next.cancelled, false);
  next.release();
}));

test('an edit begun after the build asked does not park it, and lengthens no wait for one that was open (KIT-D236)', () => withDir((dir) => {
  const scope = [join(dir, 'crate')];
  const later = join(dir, 'crate', 'src', 'later.rs');
  const asked = new Date(Date.now() - 1000).toISOString();
  openWindow({ file: later, writer: OTHER, seconds: WINDOW_S, kind: KIND.FREE });
  ticket(dir, olderName('asked-first'), { label: 'asked first', jobs: SMALL, targetDir: '/t/a', scope, writer: WRITER, ts: asked });
  ticket(dir, olderName('asked-late'), { label: 'asked late', jobs: SMALL, targetDir: '/t/b', scope, writer: WRITER });
  const reasons = Object.fromEntries(snapshot(PROBES).waiting.map((w) => [w.label, w.reason]));
  assert.doesNotMatch(reasons['asked first'], /edit to land first/);
  assert.match(reasons['asked late'], /edit to land first/, 'control: a build that asked after the edit began');
  rmSync(join(dir, 'queue'), { recursive: true });
  closeWindow({ file: later, writer: OTHER });

  const { file } = windowOver(dir);
  let calls = 0;
  const slot = acquire('/t/a', {
    label: 'parked', meta: { targetDir: '/t/a', scope, writer: WRITER },
    shouldCancel: () => {
      if (++calls === 3) {
        openWindow({ file: later, writer: OTHER, seconds: WINDOW_S, kind: KIND.FREE });
        settleWindows({ file, writer: OTHER });
      }
      return calls > 20;
    },
  });
  assert.equal(slot.cancelled, false, 'the edit that was open landed, so the build starts though another has begun');
  assert.equal(calls, 3);
  slot.release();
}));

test('a queue wait is lengthened by the time the build was parked, not by the longest a park may last', () => withDir((dir) => {
  const { file, scope } = windowOver(dir);
  const parked = [];
  let closed = 0;
  const started = Date.now();
  const slot = acquire('/t/a', {
    label: 'parked, then locked', meta: { targetDir: '/t/a', scope, writer: WRITER },
    shouldCancel: (parkedMs) => {
      parked.push(parkedMs);
      if (parked.length === 3) {
        closeWindow({ file, writer: OTHER });
        closed = Date.now() - started;
        ticket(dir, olderName('ahead'), { label: 'ahead', jobs: BUDGET, elastic: false, targetDir: '/t/a' });
        writeFileSync(join(dir, `${SLOT_PREFIX}000-holder`), JSON.stringify({ pid: process.pid, host: hostname(), label: 'holder', jobs: 1, targetDir: '/t/a', ts: new Date().toISOString() }));
      }
      return parked.length > 8;
    },
  });
  assert.equal(slot.cancelled, true);
  assert.ok(parked[2] > 0 && parked.at(-1) <= closed + POLL * 5, `parked ${parked.join(', ')} of ${closed} ms`);
  assert.ok(parked.at(-1) - parked[4] === 0, 'it grows no more once the window is closed');
}));

test('a parked build can be cancelled while it waits',() => withDir((dir) => {
  const { scope } = windowOver(dir);
  const slot = acquire('/t/a', { label: 'parked', meta: { targetDir: '/t/a', scope, writer: WRITER }, shouldCancel: polls(3) });
  assert.equal(slot.cancelled, true);
  assert.deepEqual(readdirSync(join(dir, 'queue')), [], 'its ticket is gone');
}));

test('the window wait ends at its cap, counted from the first sighting', () => withDir((dir) => {
  const { scope } = windowOver(dir);
  let clock = Date.now();
  const gate = startGate({ scope, writer: WRITER, capMs: 1000, now: () => clock });
  assert.ok(gate.window(), 'parked at first');
  clock += 999;
  assert.ok(gate.window(), 'still parked just before the cap');
  clock += 2;
  assert.equal(gate.window(), null, 'free to start at the cap');
  closeWindow({ file: join(dir, 'crate', 'src', 'eye.rs'), writer: OTHER });
  openWindow({ file: join(dir, 'crate', 'src', 'eye.rs'), writer: OTHER, seconds: WINDOW_S, kind: KIND.FREE });
  assert.equal(gate.window(), null, 'a window opened again after the cap does not park the build again');
}));

test('a writer\'s own window never parks its build', () => withDir((dir) => {
  const { scope } = windowOver(dir);
  const slot = acquire('/t/a', { label: 'own', meta: { targetDir: '/t/a', scope, writer: OTHER }, shouldCancel: polls(3) });
  assert.equal(slot.cancelled, false);
  slot.release();
}));

test('builds says a parked build waits for an edit to land, not for cores', () => withDir((dir) => {
  const { scope } = windowOver(dir);
  ticket(dir, olderName('parked'), { label: 'parked head', jobs: BUDGET, targetDir: '/t/a', scope, writer: WRITER });
  const reasons = Object.fromEntries(snapshot(PROBES).waiting.map((w) => [w.label, w.reason]));
  assert.match(reasons['parked head'], /another writer's edit to land first/);
}));

test('a build whose window wait reached its cap stands in line again while the window lasts', () => withDir((dir) => {
  const { scope } = windowOver(dir);
  // Another writer's compile holds the folder, so the build goes on waiting after its cap.
  const lock = join(dir, `${SLOT_PREFIX}000-holder`);
  writeFileSync(lock, JSON.stringify({ pid: process.pid, host: hostname(), label: 'holder', jobs: 1, targetDir: '/t/a', ts: new Date().toISOString() }));
  let newer = null;
  let reason = '';
  const slot = acquire('/t/a', {
    label: 'capped', parkCapMs: POLL * 2, meta: { targetDir: '/t/a', scope, writer: WRITER },
    shouldCancel: () => {
      const waiting = snapshot(PROBES).waiting.find((w) => w.label === 'capped');
      if (!waiting.waitedOut) return false;
      reason = waiting.reason;
      rmSync(lock);
      newer = acquire('/t/a', { label: 'newer', meta: { targetDir: '/t/a', writer: WRITER }, shouldCancel: polls(3) });
      return false;
    },
  });
  assert.match(reason, /folder lock/, 'the readout says what it waits for now');
  assert.equal(newer.cancelled, true, 'a newer build of the folder does not pass it');
  assert.equal(slot.cancelled, false);
  slot.release();
}));

test('a want above the budget counts as the budget: granted, and read out, as the budget', () => withDir((dir) => {
  const big = acquire('/t/a', { label: 'big', jobs: OVER_BUDGET, elastic: false });
  assert.equal(big.granted, BUDGET, 'the first build gets the whole budget, not 32');
  ticket(dir, '000000000000009-big-waiting', { label: 'big waiting', jobs: OVER_BUDGET, elastic: false, targetDir: '/t/b' });
  const snap = snapshot(PROBES);
  assert.match(snap.waiting[0].reason, new RegExp(`cores: wants ${BUDGET}, 0 free`));
  assert.match(formatSnapshot(snap), new RegExp(`want ${BUDGET}  pid`));
  big.release();
}));

test('a want above the budget that cannot fit yet is judged as the budget, so it holds up no smaller build', () => withDir((dir) => {
  const held = acquire('/t/a', { label: 'held', jobs: SMALL });
  ticket(dir, olderName('big'), { label: 'big', jobs: OVER_BUDGET, elastic: false, targetDir: '/t/b' });
  const small = acquire('/t/c', { label: 'small', shouldCancel: polls(3) });
  assert.equal(small.cancelled, false, 'a want above the budget that cannot fit yet does not hold a smaller build');
  held.release();
  small.release();
}));

test('a process that is gone holds no place in the queue and no folder lock', () => withDir((dir) => {
  const gone = deadPid();
  ticket(dir, olderName('dead-head'), { pid: gone, label: 'dead waiter', jobs: BUDGET, elastic: false, targetDir: '/t/a' });
  writeFileSync(join(dir, `${SLOT_PREFIX}dead-hold`), JSON.stringify({ pid: gone, host: hostname(), label: 'dead hold', jobs: BUDGET, targetDir: '/t/a', ts: new Date().toISOString() }));
  const slot = acquire('/t/a', { label: 'live', shouldCancel: polls(3) });
  assert.equal(slot.cancelled, false, 'neither the dead waiter ahead of it nor the dead hold on its folder stops it');
  assert.equal(existsSync(join(dir, `${SLOT_PREFIX}dead-hold`)), false, 'the dead hold is removed');
  assert.equal(readdirSync(join(dir, 'queue')).length, 0, 'the dead ticket is removed');
  slot.release();
}));
