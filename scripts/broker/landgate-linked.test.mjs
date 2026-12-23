// landgate-linked.test.mjs — a landing that touches a submodule's crates checks them in the submodule's own workspace and
// runs the job's own tests; no crate depending on them is compiled or tested (KIT-D211).

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdirSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { landGate } from './landgate.mjs';
import { cleanup, tempDir } from './testkit.mjs';

const lock = (rows) => rows.map(([name, deps = []]) => `[[package]]\nname = "${name}"\nversion = "0.1.0"\n${deps.length ? `dependencies = [\n${deps.map((d) => ` "${d}",\n`).join('')}]\n` : ''}`).join('\n');
const crate = (dir, name) => ({ [`${dir}/Cargo.toml`]: `[package]\nname = "${name}"\n`, [`${dir}/src/lib.rs`]: '' });

const LAYOUT = {
  'Cargo.toml': '[workspace]\nmembers = ["game", "racer"]\nexclude = ["fw"]\n',
  'Cargo.lock': lock([['fw-base'], ['fw-editor', ['fw-base']], ['fw-tool', ['fw-editor']], ['racer', ['game']], ['game', ['fw-base']]]),
  ...crate('game', 'game'),
  ...crate('racer', 'racer'),
  'fw/rust/Cargo.toml': '[workspace]\nmembers = ["base", "editor", "tool"]\n',
  'fw/rust/Cargo.lock': lock([['fw-base'], ['fw-editor', ['fw-base']], ['fw-tool', ['fw-editor']]]),
  ...crate('fw/rust/base', 'fw-base'),
  ...crate('fw/rust/editor', 'fw-editor'),
  ...crate('fw/rust/tool', 'fw-tool'),
};

function tree() {
  const dir = tempDir('landgate-linked-');
  for (const [p, text] of Object.entries(LAYOUT)) {
    mkdirSync(dirname(join(dir, p)), { recursive: true });
    writeFileSync(join(dir, p), text);
  }
  return dir;
}

const cfg = {
  landGate: 'affected',
  suite: ['cargo test'],
  repos: [{ name: 'game', path: '.', submodule: false }, { name: 'fw', path: 'fw', submodule: true }],
  affected: { check: 'CHECK', test: 'cargo test', match: 'word', mandatory: false },
};
const files = (...paths) => new Map(paths.map((p) => [p, { text: 'x' }]));
const FRAMEWORK_TEST = 'cd fw/rust && cargo test -p fw-base --test unit';
const GAME_TEST = 'cargo test -p game --test bike';

const FW_CHECK = 'cd fw/rust && CHECK -p fw-base';

test('a landing that touches only the submodule checks its crate there and runs the job tests', () => {
  const dir = tree();
  try {
    const gate = landGate(cfg, dir, { commands: [FRAMEWORK_TEST] }, files('fw/rust/base/src/lib.rs'));
    assert.deepEqual(gate.commands, [FW_CHECK, FRAMEWORK_TEST]);
  } finally { cleanup(dir); }
});

test('a linked landing checks each touched crate in its workspace and runs no dependent', () => {
  const dir = tree();
  try {
    const gate = landGate(cfg, dir, { commands: [GAME_TEST, FRAMEWORK_TEST] }, files('game/src/lib.rs', 'fw/rust/base/src/lib.rs'));
    assert.deepEqual(gate.commands, ['CHECK -p game', FW_CHECK, GAME_TEST, FRAMEWORK_TEST]);
  } finally { cleanup(dir); }
});

test('a landing with no job tests maps the submodule paths and runs no dependent', () => {
  const dir = tree();
  try {
    const gate = landGate(cfg, dir, { commands: [] }, files('fw/rust/base/src/lib.rs'));
    assert.deepEqual(gate.commands, [FW_CHECK, 'cd fw/rust && cargo test -p fw-base --lib']);
  } finally { cleanup(dir); }
});

test('a framework-own landing (cwd inside the submodule) runs no dependent either', () => {
  const dir = tree();
  try {
    const own = ['cd rust && cargo test -p fw-base --test unit'];
    const gate = landGate(cfg, join(dir, 'fw'), { commands: own }, files('rust/base/src/lib.rs'));
    assert.deepEqual(gate.commands, ['cd rust && CHECK -p fw-base', ...own]);
  } finally { cleanup(dir); }
});
