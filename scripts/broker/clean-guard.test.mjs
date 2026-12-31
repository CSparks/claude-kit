// clean-guard.test.mjs — the Node build runner refuses every `cargo clean` and runs what is none. The cargo here is a fake that
// only says it was reached: nothing is ever cleaned.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { chmodSync, mkdirSync, mkdtempSync, realpathSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { delimiter, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { HELD_ENV } from './build-env.mjs';

const RUNNER = fileURLToPath(new URL('./build-run.mjs', import.meta.url));
const REACHED = 'fake cargo reached';

function machine(t) {
  const base = realpathSync.native(mkdtempSync(join(tmpdir(), 'clean-guard-')));
  t.after(() => rmSync(base, { recursive: true, force: true }));
  const [checkout, bin] = ['checkout', 'bin'].map((n) => join(base, n));
  for (const dir of [join(checkout, '.cargo'), bin]) mkdirSync(dir, { recursive: true });
  writeFileSync(join(checkout, '.cargo', 'config.toml'), '[alias]\nwipe = "clean"\nlook = "tree"\n');
  const win = process.platform === 'win32';
  const cargo = join(bin, win ? 'cargo.cmd' : 'cargo');
  writeFileSync(cargo, win ? `@echo ${REACHED}\r\n` : `#!/bin/sh\necho ${REACHED}\n`);
  if (!win) chmodSync(cargo, 0o755);
  // The held mark runs a build untouched, with no queue asked.
  const env = {
    ...process.env, PATH: `${bin}${delimiter}${process.env.PATH}`, CLAUDE_KIT_BUILD_RUNNER: 'node', CLAUDE_KIT_BUG_STORE: join(base, 'no-kit-store'),
    CLAUDE_KIT_REAP_STAMP_DIR: join(base, 'state'), CLAUDE_KIT_BUILD_SLOT_DIR: join(base, 'slots'), [HELD_ENV]: '1',
  };
  return (line, extra = {}) => spawnSync(process.execPath, [RUNNER, 'cargo', ...line.split(' ')], { env: { ...env, ...extra }, cwd: checkout, encoding: 'utf8', windowsHide: true });
}

test('every clean is refused, whatever its form', (t) => {
  const cargo = machine(t);
  for (const line of ['clean', '+nightly -q clean -p x', 'clean --target-dir ../one', 'wipe', '--config a=1 wipe', 'a.b', '-vZfoo clean', '-qC build clean', '-C ../other wipe', '-qC ../other wipe', '-- clean']) {
    const r = cargo(line);
    assert.equal(r.status, 64, `${line}: ${r.stderr || r.stdout}`);
    assert.doesNotMatch(r.stdout, new RegExp(REACHED), `${line}: cargo never started`);
    assert.match(r.stderr, /NOT CLEANED/);
  }
  assert.equal(cargo('zap', { CARGO_ALIAS_ZAP: 'clean' }).status, 64);
});

test('what is no clean runs', (t) => {
  const cargo = machine(t);
  for (const line of ['fmt', 'look', '--version', '+nightly test clean', 'test -- clean', 'rustc -- -C opt-level=3', 'build -p clean']) {
    const r = cargo(line);
    assert.equal(r.status, 0, `${line}: ${r.stderr}`);
    assert.match(r.stdout, new RegExp(REACHED));
  }
});
