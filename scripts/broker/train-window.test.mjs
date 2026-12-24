// train-window.test.mjs — a drain waits for the queue to go quiet before it forms trains (KIT-T548):
// jobs submitted a second apart reach one train instead of the first running alone behind a long
// gate. Controls: submits further apart than the window split; with no window the first job runs alone;
// a queue quiet long enough, and one whose oldest job has waited the cap, start at once.
// Submits and drains are stamped on a clock the test owns, so machine speed decides nothing.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { normalizeBroker } from './config.mjs';
import { coalesceWait, processOnce } from './queue.mjs';
import { readResult, writeJob } from './result.mjs';
import { buildPatchJob } from './submit-lib.mjs';
import { fixture } from './patchkit.mjs';

const PASS = 'node -e "0"';
const WINDOW_MS = 2000;
const GAP_MS = 1000;

const at = (agoMs, now) => ({ submittedAt: new Date(now - agoMs).toISOString() });

test('coalesceWait: wait out the quiet window, but never past the cap, and not at all when off or empty', () => {
  const now = Date.now();
  assert.equal(coalesceWait([at(500, now)], 2000, now), 1500);
  assert.equal(coalesceWait([at(9000, now), at(500, now)], 2000, now), 1500);
  assert.equal(coalesceWait([at(2500, now), at(2100, now)], 2000, now), 0, 'quiet for the window');
  assert.equal(coalesceWait([at(10_500, now), at(500, now)], 2000, now), 0, 'the oldest job has waited the cap');
  assert.equal(coalesceWait([at(500, now)], 0, now), 0, 'off');
  assert.equal(coalesceWait([], 2000, now), 0);
});

test('the window is a config key with a default; 0 turns it off', () => {
  assert.equal(normalizeBroker('/x', {}).coalesceMs, 2000);
  assert.equal(normalizeBroker('/x', { coalesce_ms: 750 }).coalesceMs, 750);
  assert.equal(normalizeBroker('/x', { coalesce_ms: 0 }).coalesceMs, 0);
});

// Three disjoint jobs, with `submit(i, ms)` queuing one at that time and `drain(ms)` ticking the daemon once at it.
function onClock(run, coalesceMs = WINDOW_MS) {
  const s = fixture();
  try {
    const jobs = ['a', 'b', 'c'].map((n) => ({ ...buildPatchJob(s.cfg, { ticket: 'T-1', title: n }, `*** write ${n}.txt\n${n}\n`).job, commands: [PASS] }));
    const start = Date.now();
    run({
      submit: (i, ms) => writeJob(s.cfg, { ...jobs[i], submittedAt: new Date(start + ms).toISOString() }),
      drain: (ms) => processOnce(s.cfg, { coalesceMs, now: () => start + ms }),
      results: () => jobs.map((j) => readResult(s.cfg, j.id)),
    });
  } finally { s.done(); }
}

const waits = (summary) => [summary.processed.length, summary.coalescing];
const trains = (results) => new Set(results.map((r) => r.train && r.train.id)).size;

test('three submits a second apart form ONE train under the window', () => {
  onClock(({ submit, drain, results }) => {
    for (const i of [0, 1, 2]) {
      submit(i, i * GAP_MS);
      assert.deepEqual(waits(drain((i + 1) * GAP_MS)), [0, WINDOW_MS - GAP_MS], `still collecting after submit ${i + 1}`);
    }
    drain(2 * GAP_MS + WINDOW_MS);
    const done = results();
    assert.deepEqual(done.map((r) => r.status), ['passed', 'passed', 'passed']);
    assert.equal(trains(done), 1, 'one train');
    assert.equal(done[0].train.size, 3);
    assert.equal(done[0].train.builds, 1, 'one build for the three');
  });
});

test('control: a submit that arrives after the window has passed is not in the train', () => {
  onClock(({ submit, drain, results }) => {
    submit(0, 0);
    submit(1, GAP_MS);
    drain(GAP_MS + WINDOW_MS);
    submit(2, GAP_MS + WINDOW_MS);
    drain(GAP_MS + 2 * WINDOW_MS);
    const done = results();
    assert.deepEqual(done.map((r) => r.status), ['passed', 'passed', 'passed']);
    assert.equal(done[0].train.size, 2);
    assert.equal(trains(done), 2);
  });
});

test('control: with no window the first job runs alone and the rest follow separately', () => {
  onClock(({ submit, drain, results }) => {
    submit(0, 0);
    drain(0);
    submit(1, GAP_MS);
    submit(2, 2 * GAP_MS);
    drain(2 * GAP_MS);
    const done = results();
    assert.equal(done[0].train, undefined, 'the first job was taken alone');
    assert.ok(done.every((r) => r.status === 'passed'));
  }, 0);
});
