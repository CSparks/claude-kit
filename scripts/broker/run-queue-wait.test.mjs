// run-queue-wait.test.mjs — a `builds --run` still queued for cores says so, how long it has waited and how long it may wait
// (KIT-T2065); the wait files no kit bug, however long it gets (KIT-D209).

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, rmSync, utimesSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import * as queueWait from './run-queue-wait.mjs';
import { describeRun, waitingDirOf } from './detached-run.mjs';
import { BUILD_STATE, recordBuild } from './run-waiting.mjs';

const MS_PER_SECOND = 1000;
const LIMIT_S = 1200;
const QUEUED_S = 95;
const HOURS_QUEUED_S = 7200;
const record = { id: 'run-20261217204100-abcd', command: 'cargo test --release -p pits-coder --test table_reuse', root: 'D:\\dev\\pits-compression', limitS: LIMIT_S };

test('a queued run says how long it has waited and how long it may wait, and announces no filing', () => {
  const text = queueWait.queuedText(record, QUEUED_S * MS_PER_SECOND);
  assert.match(text, /queued for cores for 95 s/);
  assert.match(text, /up to 1200 s/);
  assert.match(text, /not counted in the limit/);
  assert.doesNotMatch(queueWait.queuedText(record, HOURS_QUEUED_S * MS_PER_SECOND), /kit bug|filed/);
  assert.deepEqual(Object.keys(queueWait), ['queuedText'], 'nothing here watches or files a wait');
});

test('describeRun of a running run whose build is queued carries the queue line; one not queued does not', () => {
  const dir = mkdtempSync(join(tmpdir(), 'rqw-'));
  try {
    const running = { ...record, root: dir, status: 'running', out: join(dir, 'out.txt'), startedAt: new Date().toISOString() };
    assert.doesNotMatch(describeRun(running), /queued for cores/);
    recordBuild(waitingDirOf(running), BUILD_STATE.WAITING);
    const since = (Date.now() - QUEUED_S * MS_PER_SECOND) / MS_PER_SECOND;
    utimesSync(join(waitingDirOf(running), String(process.pid)), since, since);
    assert.match(describeRun(running), /queued for cores for 9\d s/);
  } finally { rmSync(dir, { recursive: true, force: true }); }
});
