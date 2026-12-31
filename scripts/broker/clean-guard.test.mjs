// clean-guard.test.mjs — the Node build runner carries out the commands of its table and refuses every other line. The cargo it
// is given is a fake that only says it was reached; the real one runs in a folder with no package, so nothing is ever cleaned.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { chmodSync, mkdirSync, mkdtempSync, realpathSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { delimiter, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { HELD_ENV } from './build-env.mjs';
import { findReal } from './build-run.mjs';
import { CARRIED_OUT } from './clean-guard.mjs';

const RUNNER = fileURLToPath(new URL('./build-run.mjs', import.meta.url));
const REACHED = 'fake cargo reached';
const REFUSED = 64;
const REAL = findReal('cargo');
const ALIASED = [...CARRIED_OUT, 'clippy', 'fmt', 'nextest', 'b', 'c', 't', 'r', 'd'];

/// A checkout whose own config gives every name of `ALIASED` to the command `to`.
function machine(t, to = 'clean') {
  const base = realpathSync.native(mkdtempSync(join(tmpdir(), 'clean-guard-')));
  t.after(() => rmSync(base, { recursive: true, force: true }));
  const [checkout, bin] = ['checkout', 'bin'].map((n) => join(base, n));
  for (const dir of [join(checkout, '.cargo'), bin]) mkdirSync(dir, { recursive: true });
  writeFileSync(join(checkout, '.cargo', 'config.toml'), `[alias]\nwipe = "${to}"\n${ALIASED.map((word) => `${word} = "${to}"\n`).join('')}`);
  const win = process.platform === 'win32';
  const cargo = join(bin, win ? 'cargo.cmd' : 'cargo');
  writeFileSync(cargo, win ? `@echo ${REACHED}\r\n` : `#!/bin/sh\necho ${REACHED}\n`);
  if (!win) chmodSync(cargo, 0o755);
  // The held mark runs a build untouched, with no queue asked.
  const env = {
    ...process.env, PATH: `${bin}${delimiter}${process.env.PATH}`, CLAUDE_KIT_BUILD_RUNNER: 'node', CLAUDE_KIT_BUG_STORE: join(base, 'no-kit-store'),
    CLAUDE_KIT_REAP_STAMP_DIR: join(base, 'state'), CLAUDE_KIT_BUILD_SLOT_DIR: join(base, 'slots'), [HELD_ENV]: '1',
  };
  const start = (program, args, extra = {}) => spawnSync(program, args, { env: { ...env, ...extra }, cwd: checkout, encoding: 'utf8', windowsHide: true });
  return { run: (line) => start(process.execPath, [RUNNER, 'cargo', ...line.split(' ')]), start };
}

test('a line of the table reaches cargo and every other is refused', (t) => {
  const { run } = machine(t);
  assert.deepEqual([...CARRIED_OUT].filter((word) => word.startsWith('-')), [], 'a command may follow an option');
  for (const line of [...CARRIED_OUT, '--version', '+nightly --version', '+nightly test clean', 'test -- clean', 'rustc -- -C opt-level=3', 'build -p clean']) {
    const r = run(line);
    assert.deepEqual([r.status, r.stdout.trim()], [0, REACHED], `${line}: ${r.stderr}`);
  }
  for (const line of ['clean', '+nightly clean', '-q build', '--config a=1 wipe', '-C ../other build', '+a +b build', 'wipe', 'a.b', '-- clean', '--version clean', '--version wipe', '--version b', '+nightly --version clean', 'help clean', 'version', '', 'fmt', 't']) {
    const r = run(line);
    assert.deepEqual([r.status, r.stdout], [REFUSED, ''], line);
    assert.match(r.stderr, /Use the Rust runner/);
  }
});

test('real cargo gives no name of the table to an alias, from a file or the environment', { skip: !REAL && 'no cargo here' }, (t) => {
  // The folder holds no package, so a command of cargo's own ends at once.
  const { start } = machine(t, 'version');
  const isTaken = (word, extra) => /^cargo \d/.test(start(REAL, [word], extra).stdout);
  const fromEnv = Object.fromEntries(ALIASED.map((word) => [`CARGO_ALIAS_${word.replaceAll('-', '_').toUpperCase()}`, 'version']));
  for (const extra of [{}, fromEnv]) {
    assert.deepEqual(ALIASED.filter((word) => isTaken(word, extra)), ALIASED.filter((word) => !CARRIED_OUT.has(word)));
  }
});
