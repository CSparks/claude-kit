// build-wait-reason (KIT-T1996): the readout names cores as the wait only when the cores are short. Two waiters with nobody
// building read "its own start", never "waits for cores: wants 6, 14 free". Run: node --test scripts/broker/build-wait-reason.test.mjs
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { waitReason } from './build-wait-reason.mjs';

const BUDGET = 14;
const hold = (jobs) => ({ pid: 1, label: 'x', jobs, ts: new Date().toISOString() });

test('the incident: nobody building, a want of 6 and a want of 14 do not wait for cores', () => {
  for (const jobs of [6, 14]) {
    const reason = waitReason({ name: `t${jobs}`, jobs, elastic: true }, { holds: [], budget: BUDGET });
    assert.doesNotMatch(reason, /^cores:/);
    assert.match(reason, new RegExp(`^its own start: wants ${jobs}, ${BUDGET} free`));
  }
});

test('a fixed build short of cores still waits for cores', () => {
  assert.equal(waitReason({ name: 'a', jobs: 10 }, { holds: [hold(6)], budget: BUDGET }), 'cores: wants 10, 8 free');
});

test('an elastic build waits for cores only below its smallest grant', () => {
  assert.match(waitReason({ name: 'a', jobs: 10, elastic: true }, { holds: [hold(12)], budget: BUDGET }), /^cores: wants 10, 2 free$/);
  assert.match(waitReason({ name: 'a', jobs: 10, elastic: true }, { holds: [hold(8)], budget: BUDGET }), /^its own start: wants 10, 6 free/);
});
