// landgate-dependents.test.mjs — the affected land gate compiles and tests the touched crates only (KIT-D211): a crate
// that depends on one through Cargo.lock adds nothing, a path the map cannot place never widens the run.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdirSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { jobCommands } from './job-commands.mjs';
import { landCompile, landGate } from './landgate.mjs';
import { pipelineConfig } from './pipeline-config.mjs';
import { cleanup, tempDir } from './testkit.mjs';

const LOCK = [
  '[[package]]\nname = "base"\nversion = "0.1.0"\n',
  '[[package]]\nname = "mid"\nversion = "0.1.0"\ndependencies = [\n "base",\n]\n',
].join('\n');

const LAYOUT = {
  'Cargo.toml': '[workspace]\nmembers = ["crates/base", "crates/mid"]\n',
  'Cargo.lock': LOCK,
  'crates/base/Cargo.toml': '[package]\nname = "base"\n',
  'crates/base/src/lib.rs': '',
  'crates/mid/Cargo.toml': '[package]\nname = "mid"\n',
  'crates/mid/src/lib.rs': '',
};

function layout() {
  const dir = tempDir('landgate-deps-');
  for (const [p, text] of Object.entries(LAYOUT)) {
    mkdirSync(dirname(join(dir, p)), { recursive: true });
    writeFileSync(join(dir, p), text);
  }
  return dir;
}

const WHOLE = 'cargo test -p base';
const CHECK = 'cargo check --workspace --all-targets --features mid/tools';
const cfg = (more = {}) => ({ landGate: 'affected', suite: ['cargo test'], verifyDefault: [WHOLE], affected: { check: CHECK, test: 'cargo test', match: 'word', mandatory: false }, ...more });
const files = (...paths) => new Map(paths.map((p) => [p, { text: 'x' }]));
const BASE_CHECK = 'cargo check -p base --all-targets';

test('a touched crate others depend on is compiled and tested alone, with only its own features', () => {
  const dir = layout();
  try {
    assert.deepEqual(landGate(cfg(), dir, { commands: [] }, files('crates/base/src/lib.rs')).commands, [BASE_CHECK, 'cargo test -p base --lib']);
    const own = ['cargo test -p base --test unit'];
    assert.deepEqual(landGate(cfg(), dir, { commands: own }, files('crates/base/src/lib.rs')).commands, [BASE_CHECK, ...own]);
    assert.deepEqual(landGate(cfg(), dir, { commands: [] }, files('crates/mid/src/lib.rs')).commands[0], 'cargo check -p mid --all-targets --features mid/tools', 'the selected package keeps its feature');
  } finally { cleanup(dir); }
});

test('a landing that reuses a green run adds the check of the touched crates, never the whole one', () => {
  const dir = layout();
  try {
    const checks = (more, ...paths) => landCompile(cfg(more), dir, files(...paths)).checks;
    assert.deepEqual(checks({}, 'crates/base/src/lib.rs', 'Cargo.lock'), [BASE_CHECK]);
    assert.deepEqual(checks({ patchCheck: 'workspace' }, 'crates/base/src/lib.rs'), [BASE_CHECK]);
    assert.deepEqual(checks({ landGate: 'full' }, 'crates/base/src/lib.rs'), []);
    assert.match(landCompile(cfg(), dir, files('Cargo.toml')).selection.notCompiled, /no changed path is in a crate/);
  } finally { cleanup(dir); }
});

test('a path the map cannot place adds no workspace check and no suite run', () => {
  const dir = layout();
  try {
    const mixed = landGate(cfg(), dir, { commands: [] }, files('crates/base/src/lib.rs', 'Cargo.toml'));
    assert.deepEqual(mixed.commands, [BASE_CHECK, 'cargo test -p base --lib']);
    assert.deepEqual(mixed.selection.unmapped, ['Cargo.toml']);
    const alone = landGate(cfg(), dir, { commands: [] }, files('Cargo.toml'));
    assert.deepEqual([alone.commands, alone.selection.dropped], [[], [WHOLE]], 'verify_default runs a whole crate, so it leaves');
    const named = 'cargo test -p base --test unit';
    const targeted = landGate(cfg(), dir, { commands: [named] }, files('Cargo.toml'));
    assert.deepEqual(targeted.commands, [named], 'a targeted command runs as given');
    assert.match(targeted.selection.notCompiled, /no changed path is in a crate/);
    assert.equal(mixed.selection.notCompiled, undefined, 'a placed crate was compiled');
  } finally { cleanup(dir); }
});

test('a list a gate chose runs as it is, empty included; a job without one takes verify_default', () => {
  assert.deepEqual(jobCommands(cfg(), { commands: [], exactCommands: true }), []);
  assert.deepEqual(jobCommands(cfg(), { commands: [] }), [WHOLE]);
});

test('a config that still sets `affected.dependents` reads, and the key does nothing', () => {
  const read = pipelineConfig({ land_gate: 'affected', affected: { dependents: true } }, ['x'], {});
  assert.equal(read.landGate, 'affected');
  assert.ok(!('dependents' in read.affected));
});

test('a config that still sets `pin_test_args` reads, and the key does nothing', () => {
  const read = pipelineConfig({ land_gate: 'affected', pin_test_args: ['-P', 'pin'] }, ['x'], {});
  assert.equal(read.landGate, 'affected');
  assert.ok(!('pinTestArgs' in read));
});

test('the default gate compiles and runs only the named tests; the others are explicit opt-ins', () => {
  assert.equal(pipelineConfig({}, ['x'], {}).landGate, 'check', '(KIT-T1115)');
  assert.equal(pipelineConfig({ land_gate: 'affected' }, ['x'], {}).landGate, 'affected');
  assert.equal(pipelineConfig({ land_gate: 'full' }, ['x'], {}).landGate, 'full');
  assert.equal(pipelineConfig({}, ['x'], {}).suiteSchedule, 'nightly');
  assert.equal(pipelineConfig({ suite_every: 5 }, ['x'], {}).suiteSchedule, 'cadence', 'suite_every opts out of the nightly slot');
});
