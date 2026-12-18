// run-queue-wait.test.mjs — a `builds --run` whose builds wait in the core queue past the 5-minute ceiling is filed once as a
// kit bug naming who held the cores, and a run still queued says so, how long it has waited and how long it may wait (KIT-T2065).

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, rmSync, utimesSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { LONG_HOLD_MS } from './build-grant.mjs';
import { queueWaitWatch, queuedText } from './run-queue-wait.mjs';
import { describeRun } from './detached-run.mjs';

const MS_PER_SECOND = 1000;
const LIMIT_S = 1200;
const QUEUED_S = 95;
const record = { id: 'run-20261217204100-abcd', command: 'cargo test --release -p pits-coder --test table_reuse', root: 'D:\\dev\\pits-compression', limitS: LIMIT_S };
const holder = { name: 'slot-x', pid: 67508, jobs: 3, label: 'D:\\dev\\rapid-game-refactor\\rust: cargo nextest run -p rg-ui-bevy', cwd: 'D:\\dev\\rapid-game-refactor\\rust', ts: new Date(Date.now() - 868 * MS_PER_SECOND).toISOString() };

const reason = 'memory: wants 4, 5 cores free, but 13 GiB commit memory is free and a start on 4 cores needs 16 GiB (4 GiB a core)';
const state = () => ({
  budget: 8, holds: [holder],
  waiting: [{ cwd: 'D:\\dev\\other', reason: 'cores: wants 2, 0 free' }, { cwd: 'D:/dev/pits-compression/rust', reason }],
});

test('a run whose queue wait passes the ceiling files one kit bug with its queue reason and the holders; under it, nothing', async () => {
  const filed = [];
  const check = queueWaitWatch(record, { file: (bug) => filed.push(bug), state });
  assert.equal(await check(LONG_HOLD_MS - 1), null, 'under the ceiling');
  const bug = await check(LONG_HOLD_MS + 6 * 60000);
  assert.ok(bug, 'filed past the ceiling');
  assert.equal(await check(LONG_HOLD_MS + 7 * 60000), null, 'filed once per run');
  assert.equal(filed.length, 1);
  assert.equal(filed[0].shape, 'build-budget:queue-wait-over-ceiling:D:\\dev\\pits-compression');
  assert.equal(filed[0].project, record.root);
  assert.match(filed[0].title, /waited past the 5-minute ceiling/);
  assert.match(filed[0].detail, /^waited 11 min for cores, still waiting; the queue's reason: memory: wants 4, 5 cores free/, 'what varies leads, inside the 300 characters a repeat comment keeps');
  assert.match(filed[0].detail, /up to 1200 s/);
  assert.match(filed[0].detail, /pid 67508 .*rapid-game-refactor.*rg-ui-bevy/);
  assert.doesNotMatch(filed[0].detail, /cores: wants 2, 0 free/, "another project's waiter is not this run's reason");
});

test('a filer that throws costs the run nothing', async () => {
  const check = queueWaitWatch(record, { file: () => { throw new Error('store gone'); }, state: () => ({ budget: 8, holds: [], waiting: [] }) });
  assert.equal(await check(LONG_HOLD_MS + 1), null);
});

test('a queued run says how long it has waited, how long it may wait and that the wait is filed past the ceiling', () => {
  const text = queuedText(record, QUEUED_S * MS_PER_SECOND);
  assert.match(text, /queued for cores for 95 s/);
  assert.match(text, /up to 1200 s/);
  assert.match(text, /not counted in the limit/);
  assert.match(text, /past 300 s/);
});

test('describeRun of a running run whose build is queued carries the queue line; one not queued does not', () => {
  const dir = mkdtempSync(join(tmpdir(), 'rqw-'));
  try {
    const running = { ...record, root: dir, status: 'running', out: join(dir, 'out.txt'), startedAt: new Date().toISOString() };
    assert.doesNotMatch(describeRun(running), /queued for cores/);
    const runs = join(dir, 'target', 'broker', 'runs');
    mkdirSync(runs, { recursive: true });
    const waiting = join(runs, `${record.id}.json.waiting`);
    writeFileSync(waiting, '');
    const since = (Date.now() - QUEUED_S * MS_PER_SECOND) / MS_PER_SECOND;
    utimesSync(waiting, since, since);
    assert.match(describeRun(running), /queued for cores for 9\d s/);
  } finally { rmSync(dir, { recursive: true, force: true }); }
});
