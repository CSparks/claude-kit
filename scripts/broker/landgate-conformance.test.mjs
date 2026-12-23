// landgate-conformance.test.mjs — `affected.conformance`, the framework conformance test, joins a landing only when the
// change maps to the test target it names, and runs once (KIT-T690, KIT-D211).

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdirSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { landGate } from './landgate.mjs';
import { cleanup, tempDir } from './testkit.mjs';

const CONFORMANCE = 'cargo t -p app --test conformance';
const LAYOUT = {
  'Cargo.toml': '[workspace]\nmembers = ["crates/app"]\n',
  'crates/app/Cargo.toml': '[package]\nname = "app"\n',
  'crates/app/src/lib.rs': '',
  'crates/app/src/camera.rs': '',
  'crates/app/src/sound.rs': '',
  'crates/app/tests/conformance.rs': 'use app::camera;\n',
};

function layout() {
  const dir = tempDir('landgate-conf-');
  for (const [p, text] of Object.entries(LAYOUT)) {
    mkdirSync(dirname(join(dir, p)), { recursive: true });
    writeFileSync(join(dir, p), text);
  }
  return dir;
}

function run(landMode, path, commands = [], conformance = CONFORMANCE) {
  const dir = layout();
  const cfg = { landGate: landMode, patchCheck: 'touched', suite: ['cargo test'], verifyDefault: [], affected: { check: 'CHECK', test: 'cargo test', match: 'word', mandatory: false, conformance } };
  try {
    return (landGate(cfg, dir, { commands }, new Map([[path, { text: 'x' }]])) || { commands }).commands;
  } finally { cleanup(dir); }
}

const count = (commands) => commands.filter((c) => c === CONFORMANCE).length;
const OWN = 'cargo test -p app --test unit';

test('a change that maps to the conformance target runs it once', () => {
  assert.deepEqual(run('affected', 'crates/app/src/camera.rs'), ['CHECK -p app', 'cargo test -p app --lib --test conformance'], 'the mapped run is the conformance run');
  assert.equal(count(run('affected', 'crates/app/src/camera.rs', [OWN])), 1, 'a job with its own list');
  assert.equal(count(run('check', 'crates/app/src/camera.rs')), 1, 'the check gate');
});

test('a change that does not map to it runs none', () => {
  for (const mode of ['affected', 'check']) {
    assert.equal(count(run(mode, 'crates/app/src/sound.rs', [OWN])), 0, mode);
    assert.equal(count(run(mode, 'elsewhere/new_module.rs', [OWN])), 0, `${mode}: a path the map cannot place`);
  }
  assert.ok(!run('affected', 'crates/app/src/sound.rs').some((c) => c.includes('conformance')));
});

test('a job that names it runs it once', () => {
  for (const mode of ['affected', 'check']) {
    assert.equal(count(run(mode, 'crates/app/src/sound.rs', [CONFORMANCE])), 1, mode);
    assert.equal(count(run(mode, 'crates/app/src/camera.rs', [CONFORMANCE])), 1, `${mode}, mapped too`);
  }
  const spelled = 'cargo test -p app --test conformance';
  assert.deepEqual(run('affected', 'crates/app/src/camera.rs', [spelled]), ['CHECK -p app', spelled], 'another spelling of the same target');
});

test('control: no conformance configured adds nothing', () => {
  assert.equal(count(run('affected', 'crates/app/src/camera.rs', [OWN], null)), 0);
});
