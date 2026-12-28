// build-wait-reason (KIT-T1996): the readout names cores as the wait only when the cores are short. Two waiters with nobody
// building read "its own start", never "waits for cores: wants 6, 14 free". Run: node --test scripts/broker/build-wait-reason.test.mjs
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { lockHolder, waitReason } from './build-wait-reason.mjs';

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

test('the pits incident: cores free but too little commit memory for the smallest start reads as memory, never "the cores are there"', () => {
  const GIB = 2 ** 30;
  const old = { pid: 1, label: 'x', jobs: 3, ts: new Date(Date.now() - 868000).toISOString() };
  const reason = waitReason({ name: 'a', jobs: 4, elastic: true }, { holds: [old], budget: 8, commitFreeBytes: 13 * GIB });
  assert.match(reason, /^memory: wants 4, 5 cores free, but 13 GiB commit memory is free and a start on 4 cores needs 16 GiB \(4 GiB a core\)$/);
  assert.match(waitReason({ name: 'a', jobs: 4, elastic: true }, { holds: [old], budget: 8, commitFreeBytes: 40 * GIB }), /^its own start:/, 'control: memory enough');
});

test('the folder of a shared build is taken until its last member has started', () => {
  const round = { pid: 7, label: 'cargo test --no-run', jobs: 1, phase: 'compiling', folder: 'D:\\game\\target', turn: '002' };
  assert.equal(lockHolder({ name: '003', targetDir: 'd:/game/target' }, [round]), round);
  assert.equal(lockHolder({ name: '002', targetDir: 'd:/game/target' }, [round]), null, 'the member whose turn it is waits for cores alone');
  assert.equal(lockHolder({ targetDir: 'd:/other/target' }, [round]), null);
});

test('an elastic build waits for cores only below its smallest grant', () => {
  assert.match(waitReason({ name: 'a', jobs: 10, elastic: true }, { holds: [hold(12)], budget: BUDGET }), /^cores: wants 10, 2 free$/);
  assert.match(waitReason({ name: 'a', jobs: 10, elastic: true }, { holds: [hold(8)], budget: BUDGET }), /^its own start: wants 10, 6 free/);
});
