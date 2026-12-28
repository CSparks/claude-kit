// shim-gate.test.mjs — a build and the free space of its drive: before, while and after it (KIT-T2267).
// The drive is the real one; the configured floor decides whether it counts as full. Run: node --test scripts/build-sweep/shim-gate.test.mjs

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { chmodSync, existsSync, writeFileSync } from 'node:fs';
import { delimiter, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { driveOf } from './drives.mjs';
import { buildFolder, listing, scratch, unit } from './fixture.mjs';
import { afterBuild, beforeBuild, profileFolderOf, whileBuilding } from './shim-gate.mjs';
import { GIB, storageConfigPath } from './storage-config.mjs';

const RUNNER = fileURLToPath(new URL('../broker/build-run.mjs', import.meta.url));
const NEVER_ENOUGH = 10 ** 7;
const HASH = 'aaaaaaaaaaaaaaaa';
const REFUSED = 64;
const SLOW_BUILD_MS = 60000;

function place() {
  const s = scratch('shim-gate');
  const cwd = s.at('app');
  const debug = buildFolder(join(cwd, 'target'));
  unit(debug, { pkg: 'x', unit: 'lib-x', hash: HASH, ageDays: 30 });
  process.env.CLAUDE_KIT_REGISTRY = join(s.home, 'registry.json');
  process.env.CLAUDE_KIT_BUILD_SLOT_DIR = join(s.home, 'slots');
  process.env.CLAUDE_KIT_REAP_STAMP_DIR = join(s.home, 'state');
  writeFileSync(process.env.CLAUDE_KIT_REGISTRY, JSON.stringify({ projects: { app: cwd }, excluded: [s.at('off')] }));
  const configure = (config) => writeFileSync(storageConfigPath(), JSON.stringify(config));
  return { ...s, cwd, debug, configure, build: { args: ['build'], targetDir: join(cwd, 'target'), cwd } };
}

async function spoken(what) {
  const write = process.stderr.write;
  let said = '';
  process.stderr.write = (text) => { said += text; return true; };
  try {
    return { result: await what(), said };
  } finally {
    process.stderr.write = write;
  }
}

test('the profile folder a build writes into is read from its arguments', () => {
  const at = (...args) => profileFolderOf({ args, targetDir: 't', cwd: '/x' }).split(/[\\/]/).join('/');
  assert.deepEqual(
    [at('build'), at('build', '--release'), at('build', '-r'), at('build', '--profile', 'dist'), at('test', '--profile=test'), at('build', '--target', 'wasm32-unknown-unknown'), at('run', '--', '--release')],
    ['t/debug', 't/release', 't/release', 't/dist', 't/debug', 't/wasm32-unknown-unknown/debug', 't/debug'],
  );
});

test('a drive with room: no word, no refusal', async () => {
  const p = place();
  p.configure({ mode: 'enforce', floorGb: 0.001 });
  assert.deepEqual(await spoken(() => beforeBuild(p.build)), { result: null, said: '' });
  assert.equal(whileBuilding(p.build).poll(), null);
  p.remove();
});

test('under the floor with the switch off: one warning, nothing deleted, the build goes on', async () => {
  const p = place();
  p.configure({ floorGb: NEVER_ENOUGH });
  const before = listing(p.root);
  const { result, said } = await spoken(() => beforeBuild(p.build));
  assert.equal(result, null);
  assert.match(said, /^\[build-storage\] warning: drive \S+ has [\d.]+ GB free, under its floor of/);
  const started = [];
  const watch = whileBuilding(p.build, { start: (a) => started.push(a) });
  const polled = await spoken(() => [watch.poll(), watch.poll()]);
  assert.deepEqual([polled.result, polled.said.split('\n').length - 1, started], [[null, null], 1, []]);
  assert.deepEqual(listing(p.root), before);
  p.remove();
});

test('under the floor with the switch on: old output goes first, then the refusal names drive, free space and what holds it', async () => {
  const p = place();
  p.configure({ mode: 'enforce', floorGb: NEVER_ENOUGH });
  const { result } = await spoken(() => beforeBuild(p.build));
  assert.equal(existsSync(join(p.debug, 'deps', `libx-${HASH}.rlib`)), false, 'the least recently used unit was cleared');
  assert.match(result, /^not started: drive \S+ has [\d.]+ GB free, under its floor of [\d.]+ GB after clearing old build output\. build output there: app [\d.]+ GB; everything else: [\d.]+ GB$/);
  p.remove();
});

test('while a build runs: a clearing beside it under the floor, not twice in a row, and a stop before the drive is full', () => {
  const p = place();
  const free = driveOf(p.cwd).free / GIB;
  p.configure({ mode: 'enforce', floorGb: free * 2 });
  const started = [];
  let clock = 0;
  const watch = whileBuilding(p.build, { start: (a) => started.push(a), now: () => clock });
  assert.deepEqual([watch.poll(), watch.poll(), started.length], [null, null, 1]);
  clock = SLOW_BUILD_MS * 10;
  watch.poll();
  assert.deepEqual(started, [['--check'], ['--check']]);
  p.configure({ mode: 'enforce', floorGb: free * 100 });
  assert.match(watch.poll(), /^stopped the build: drive \S+ has only [\d.]+ GB free/);
  p.remove();
});

test('after a build its folder is handed to a sweep of its own; no folder, no sweep', () => {
  const p = place();
  const started = [];
  const start = (a) => started.push(a);
  afterBuild(p.build, { start });
  afterBuild({ ...p.build, args: ['build', '--release'] }, { start });
  assert.deepEqual(started, [['--after-build', p.build.targetDir]]);
  p.remove();
});

test('an excluded tree, a broken start and a test budget without a ledger of its own never touch a build', async () => {
  const p = place();
  p.configure({ mode: 'enforce', floorGb: NEVER_ENOUGH });
  const started = [];
  const outside = { ...p.build, cwd: p.at('off', 'fleet') };
  assert.equal(await beforeBuild(outside), null);
  assert.equal(whileBuilding(outside).poll(), null);
  afterBuild(outside, { start: (a) => started.push(a) });
  assert.deepEqual(started, []);
  const { said } = await spoken(() => afterBuild(p.build, { start: () => { throw new Error('no more processes'); } }));
  assert.match(said, /the storage check failed, the build goes on: no more processes/);
  delete process.env.CLAUDE_KIT_SWEEP_HOME;
  assert.equal(await beforeBuild(p.build), null);
  p.remove();
});

function runShim(p, script) {
  const probe = join(p.home, 'probe.mjs');
  writeFileSync(probe, script);
  const win = process.platform === 'win32';
  const cargo = join(p.home, win ? 'cargo.cmd' : 'cargo');
  writeFileSync(cargo, win ? `@"${process.execPath}" "${probe}" %*\r\n` : `#!/bin/sh\nexec "${process.execPath}" "${probe}" "$@"\n`);
  if (!win) chmodSync(cargo, 0o755);
  const env = {
    ...process.env, PATH: `${p.home}${delimiter}${process.env.PATH}`, CLAUDE_KIT_BUG_STORE: join(p.home, 'no-kit-store'), CLAUDE_KIT_BUILD_BUDGET_FILE: join(p.home, 'budget.json'),
    CLAUDE_KIT_GAME_RUNNING: '0', CLAUDE_KIT_BUILD_MAX_WAIT_S: '5', CLAUDE_KIT_COMMIT_FREE_BYTES: String(2 ** 40),
  };
  delete env.CLAUDE_KIT_BUILD_HELD;
  delete env.CARGO_TARGET_DIR;
  return spawnSync(process.execPath, [RUNNER, 'cargo', 'build', '--target-dir', p.build.targetDir], { env, cwd: p.cwd, encoding: 'utf8', timeout: SLOW_BUILD_MS });
}

test('the shim itself: refuses with one line, or warns and builds', () => {
  const p = place();
  p.configure({ mode: 'enforce', floorGb: NEVER_ENOUGH });
  const refused = runShim(p, 'console.log("BUILT");');
  assert.equal(refused.status, REFUSED, refused.stderr);
  assert.match(refused.stderr, /NOT BUILT: not started: drive \S+ has/);
  assert.doesNotMatch(refused.stdout, /BUILT/);
  p.configure({ floorGb: NEVER_ENOUGH });
  const warned = runShim(p, 'console.log("BUILT");');
  assert.equal(warned.status, 0, warned.stderr);
  assert.match(warned.stdout, /BUILT/);
  assert.match(warned.stderr, /\[build-storage\] warning/);
});

test('the shim itself: a build that runs the drive down is stopped', () => {
  const p = place();
  p.configure({ mode: 'enforce', floorGb: 0.001 });
  const full = JSON.stringify({ mode: 'enforce', floorGb: NEVER_ENOUGH });
  const fill = `import { writeFileSync } from 'node:fs'; if (process.argv.includes('build')) { writeFileSync(${JSON.stringify(storageConfigPath())}, ${JSON.stringify(full)}); setTimeout(() => console.log('FINISHED'), ${SLOW_BUILD_MS}); }`;
  const r = runShim(p, fill);
  assert.match(r.stderr, /NOT BUILT: stopped the build: drive \S+ has only/);
  assert.doesNotMatch(r.stdout, /FINISHED/);
  assert.notEqual(r.status, 0);
});
