// shim-path.test.mjs — the build shims never take themselves for the real tool (KIT-T1830). The runner found the real cargo by
// skipping its own shim folder compared as text; reached through the runtime's `current` junction, PATH named the same folder
// another way, the shim took itself for cargo and started itself without end.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { chmodSync, mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync, symlinkSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { delimiter, dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { findReal } from './build-run.mjs';
import { DEPTH_ENV, MAX_DEPTH } from './shim-path.mjs';

const RUN_LIMIT_MS = 30 * 1000;
const CAP_HOPS = 3;
const LINK_TYPE = process.platform === 'win32' ? 'junction' : 'dir';
const TOOLS = ['cargo', 'cargo.cmd', 'cargo-nextest', 'cargo-nextest.cmd', 'cargo-ndk', 'cargo-ndk.cmd'];

function folderWith(dir) {
  mkdirSync(dir, { recursive: true });
  for (const name of TOOLS) writeFileSync(join(dir, name), '');
  return dir;
}

function layout() {
  const base = realpathSync(mkdtempSync(join(tmpdir(), 'shim-path-')));
  const own = folderWith(join(base, 'rt', 'aaa1111', 'bin', 'build-shims'));
  const older = folderWith(join(base, 'rt', 'bbb2222', 'bin', 'build-shims'));
  symlinkSync(join(base, 'rt', 'aaa1111'), join(base, 'rt', 'current'), LINK_TYPE);
  const viaCurrent = join(base, 'rt', 'current', 'bin', 'build-shims');
  const checkout = folderWith(join(base, 'checkout', 'bin', 'build-shims'));
  const real = folderWith(join(base, 'cargo-home', 'bin'));
  return { base, own, older, viaCurrent, checkout, real };
}

function orders(items) {
  if (items.length < 2) return [items];
  return items.flatMap((item, at) => orders([...items.slice(0, at), ...items.slice(at + 1)]).map((rest) => [item, ...rest]));
}

const inside = (file, dir) => file !== null && realpathSync(dirname(file)).toLowerCase() === realpathSync(dir).toLowerCase();

test('findReal finds the real tool wherever the shim folders stand on PATH, spelled any way', () => {
  const { base, own, older, viaCurrent, checkout, real } = layout();
  try {
    for (const tool of ['cargo', 'cargo-nextest', 'cargo-ndk']) {
      for (const order of orders([own, older, viaCurrent, checkout, real])) {
        const found = findReal(tool, { PATH: order.join(delimiter) }, own);
        assert.ok(inside(found, real), `${tool} with PATH ${order.map((d) => d.slice(base.length)).join(delimiter)} found ${found}`);
      }
    }
  } finally { rmSync(base, { recursive: true, force: true }); }
});

test('a cargo started through the junction path starts the real cargo once; a regression is stopped at the depth cap', () => {
  const base = realpathSync(mkdtempSync(join(tmpdir(), 'shim-e2e-')));
  const log = join(base, 'starts.log');
  const realDir = join(base, 'real');
  mkdirSync(realDir);
  const probe = join(realDir, 'probe.mjs');
  writeFileSync(probe, `import { appendFileSync } from 'node:fs'; appendFileSync(${JSON.stringify(log)}, 'x');`);
  const win = process.platform === 'win32';
  writeFileSync(join(realDir, win ? 'cargo.cmd' : 'cargo'), win ? `@"${process.execPath}" "${probe}" %*\r\n` : `#!/bin/sh\nexec "${process.execPath}" "${probe}" "$@"\n`);
  if (!win) chmodSync(join(realDir, 'cargo'), 0o755);
  const repo = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
  symlinkSync(repo, join(base, 'current'), LINK_TYPE);
  const shims = join(base, 'current', 'bin', 'build-shims');
  try {
    const started = spawnSync(process.execPath, [join(base, 'current', 'scripts', 'broker', 'build-run.mjs'), 'cargo', '--version'], {
      cwd: base, encoding: 'utf8', timeout: RUN_LIMIT_MS,
      env: { ...process.env, CLAUDE_KIT_REAP_STAMP_DIR: join(base, 'state'), PATH: [shims, realDir].join(delimiter), [DEPTH_ENV]: String(MAX_DEPTH - CAP_HOPS) },
    });
    assert.equal(started.status, 0, `${started.stdout}${started.stderr}`);
    assert.equal(readFileSync(log, 'utf8'), 'x', 'the real cargo started once');
  } finally { rmSync(base, { recursive: true, force: true }); }
});

test('a start already at the depth cap is refused with a plain message and starts nothing', () => {
  const base = mkdtempSync(join(tmpdir(), 'shim-cap-'));
  try {
    const refused = spawnSync(process.execPath, [fileURLToPath(new URL('./build-run.mjs', import.meta.url)), 'cargo', '--version'], {
      cwd: base, encoding: 'utf8', timeout: RUN_LIMIT_MS, env: { ...process.env, CLAUDE_KIT_REAP_STAMP_DIR: join(base, 'state'), [DEPTH_ENV]: String(MAX_DEPTH) },
    });
    assert.notEqual(refused.status, 0);
    assert.match(refused.stderr, /started itself/);
  } finally { rmSync(base, { recursive: true, force: true }); }
});

test('findReal finds nothing when only shim folders are on PATH', () => {
  const { base, own, older, viaCurrent, checkout } = layout();
  try {
    assert.equal(findReal('cargo', { PATH: [viaCurrent, older, checkout].join(delimiter) }, own), null);
    assert.equal(findReal('cargo', { PATH: [own, viaCurrent].join(delimiter) }, own), null);
  } finally { rmSync(base, { recursive: true, force: true }); }
});
