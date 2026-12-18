// run-waiting.test.mjs — the run's clock stops only while every live build of the run waits in the queue (KIT-T2110, KIT-T1804).

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { BUILD_STATE, pidAlive, readWaiting, recordBuild } from './run-waiting.mjs';
import { clearWaiting, markWaiting, WAITING_ENV } from './queue-timeout.mjs';

const folder = () => join(mkdtempSync(join(tmpdir(), 'rw-')), 'run.waiting');
const DEAD_PID = 2 ** 22 + 12345;

test('no folder and an empty folder pause nothing', () => {
  assert.deepEqual(readWaiting(join(tmpdir(), 'rw-never-made')), { waiting: false, since: 0 });
});

test('one build waiting pauses the run; the same build running does not', () => {
  const dir = folder();
  recordBuild(dir, BUILD_STATE.WAITING, process.pid);
  const waiting = readWaiting(dir);
  assert.equal(waiting.waiting, true);
  assert.ok(waiting.since > 0);
  recordBuild(dir, BUILD_STATE.RUNNING, process.pid);
  assert.deepEqual(readWaiting(dir), { waiting: false, since: 0 });
});

test('a waiting build beside a running one pauses nothing; with both waiting the run is paused', () => {
  const dir = folder();
  const alive = () => true;
  recordBuild(dir, BUILD_STATE.WAITING, 101);
  recordBuild(dir, BUILD_STATE.RUNNING, 102);
  assert.equal(readWaiting(dir, { alive }).waiting, false);
  recordBuild(dir, BUILD_STATE.WAITING, 102);
  assert.equal(readWaiting(dir, { alive }).waiting, true);
});

test('a build whose process is gone is ignored and its file removed', () => {
  const dir = folder();
  recordBuild(dir, BUILD_STATE.WAITING, DEAD_PID);
  assert.equal(pidAlive(DEAD_PID), false);
  assert.equal(readWaiting(dir).waiting, false);
  assert.equal(existsSync(join(dir, String(DEAD_PID))), false);
  recordBuild(dir, BUILD_STATE.WAITING, DEAD_PID);
  recordBuild(dir, BUILD_STATE.RUNNING, process.pid);
  assert.equal(readWaiting(dir).waiting, false);
});

test('a dead running build does not hold the pause open or closed: only live builds are judged', () => {
  const dir = folder();
  recordBuild(dir, BUILD_STATE.RUNNING, DEAD_PID);
  recordBuild(dir, BUILD_STATE.WAITING, process.pid);
  assert.equal(readWaiting(dir).waiting, true);
});

test('markWaiting and clearWaiting write this process\'s state in the folder the run names', () => {
  const dir = folder();
  const env = { [WAITING_ENV]: dir };
  markWaiting(env);
  assert.equal(readWaiting(dir).waiting, true);
  clearWaiting(env);
  assert.equal(readWaiting(dir).waiting, false);
  assert.doesNotThrow(() => markWaiting({}));
});
