// autopin-affected.test.mjs — an auto-pin names no command: its landing gate chooses what the pin compiles
// (KIT-D211). Submit accepts that from an auto-pin alone; any other pin-only job must still name its check.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { buildPatchJob, SUITE_REFUSAL } from './submit-lib.mjs';
import { parseFlags } from './cli.mjs';
import { readBrokerConfig } from './config.mjs';
import { pinSubmitArgs } from './autopin.mjs';
import { g } from './patchkit.mjs';
import { setup } from './subkit.mjs';

const CHECK = 'node -v';
const REPOS = '  repos:\n    - { name: super, path: ., main: main, remote: origin }\n    - { name: rapid-game, path: rapid-game, main: main, remote: origin, submodule: true, pin_in: ., auto_pin: true }\n';

// pinSubmitArgs reads the consumer's own config file, as the detached submit does.
function consumer(gate) {
  const t = setup();
  mkdirSync(join(t.root, '.ai'), { recursive: true });
  const affected = gate ? `  land_gate: affected\n  affected: { check: ${CHECK}, test: ${CHECK} }\n` : '';
  writeFileSync(join(t.root, '.ai', 'config.yml'), `broker:\n  verify_default:\n    - node -p 1\n${affected}${REPOS}`);
  return { t, cfg: readBrokerConfig(t.root), sha: g(['rev-parse', 'HEAD'], t.sub) };
}
const argsFor = (c) => pinSubmitArgs(c.t.root, { name: 'rapid-game' }, c.sha, { ticket: 'RG-T1', origin: 'j-origin' });

test('an auto-pin names no command and is accepted by an affected-gate consumer', () => {
  const c = consumer(true);
  try {
    const args = argsFor(c);
    assert.equal(args.includes('--test'), false);
    const out = buildPatchJob(c.cfg, parseFlags(args), '');
    assert.ok(out.job, JSON.stringify(out.error || out.result));
    assert.deepEqual([out.job.commands, out.job.land, out.job.autoPin, out.job.pins.map((p) => p.sha)], [[], true, 'j-origin', [c.sha]]);
  } finally { c.t.done(); }
});

test('negative control: a pin that is not an auto-pin and names no check is refused under the affected gate', () => {
  const c = consumer(true);
  try {
    const args = argsFor(c);
    const manual = args.filter((a, i) => a !== '--auto-pin' && args[i - 1] !== '--auto-pin');
    assert.equal(buildPatchJob(c.cfg, parseFlags(manual), '').error, SUITE_REFUSAL);
  } finally { c.t.done(); }
});
