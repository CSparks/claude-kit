// build-probes (KIT-T1996): a machine probe that hangs ends at its time limit, so a waiting build's poll never wedges in it and
// holds up every build queued behind it. Run: node --test scripts/broker/build-probes.test.mjs
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { PROBE_TIMEOUT_MS, probeOutput } from './build-probes.mjs';

const HANG_MS = 60000;
const LIMIT_MS = 500;
const SLACK_MS = 5000;
const hung = ['-e', `setTimeout(() => {}, ${HANG_MS})`];

test('a probe command that hangs returns null at its time limit', () => {
  const started = Date.now();
  const out = probeOutput(process.execPath, hung, { timeoutMs: LIMIT_MS });
  assert.equal(out, null);
  assert.ok(Date.now() - started < LIMIT_MS + SLACK_MS, `took ${Date.now() - started} ms`);
});

test('a probe that answers returns its output', () => {
  assert.equal(probeOutput(process.execPath, ['-e', 'process.stdout.write("16")']), '16');
});

test('the default time limit is well under the minutes a stalled readout showed', () => {
  assert.ok(PROBE_TIMEOUT_MS > 0 && PROBE_TIMEOUT_MS < HANG_MS);
});
