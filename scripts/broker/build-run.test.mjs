// build-run.test.mjs — the build runner end to end with a fake cargo (KIT-D135): a compiling command is cut to
// the cores it holds, anything else passes untouched, and a project's `-j 24` never reaches cargo above the budget.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { chmodSync, existsSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { hostname, tmpdir } from 'node:os';
import { delimiter, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { classify } from './build-classify.mjs';
import { HELD_ENV } from './build-env.mjs';
import { LONG_HOLD_MS, MIN_ELASTIC_GRANT } from './build-grant.mjs';
import { SLOT_PREFIX } from './build-slot-store.mjs';
import { findReal } from './build-run.mjs';
import { requestedCores } from './build-env.mjs';
import { clampJobs, requestedJobs } from './jobs-flags.mjs';
import { copyName, withCopyRunner } from './test-exe-copy.mjs';

const RUNNER = fileURLToPath(new URL('./build-run.mjs', import.meta.url));
const PHYSICAL = 16;
const BUDGET = 14;
const GAME_BUDGET = 8;
const PLENTY_OF_MEMORY = 2 ** 40;

function fakeCargo(dir) {
  const probe = join(dir, 'probe.mjs');
  writeFileSync(probe, 'const e = process.env; console.log(JSON.stringify({ args: process.argv.slice(2), jobs: e.CARGO_BUILD_JOBS, test: e.RUST_TEST_THREADS, nextest: e.NEXTEST_TEST_THREADS, held: e.CLAUDE_KIT_BUILD_HELD }));');
  const win = process.platform === 'win32';
  const file = join(dir, win ? 'cargo.cmd' : 'cargo');
  writeFileSync(file, win ? `@"${process.execPath}" "${probe}" %*\r\n` : `#!/bin/sh\nexec "${process.execPath}" "${probe}" "$@"\n`);
  if (!win) chmodSync(file, 0o755);
}

// The arguments with the copy runner's `--config` pair removed (KIT-T1677), for the tests that check the jobs clamp alone.
function withoutCopyRunner(args) {
  const at = args.findIndex((a, i) => a === '--config' && /test-exe-copy\.mjs/.test(args[i + 1] || ''));
  return at < 0 ? args : [...args.slice(0, at), ...args.slice(at + 2)];
}

function holdCores(dir, jobs, ageMs) {
  const slots = join(dir, 'slots');
  mkdirSync(slots, { recursive: true });
  const rec = { pid: process.pid, host: hostname(), jobs, label: 'other build', cwd: dir, ts: new Date(Date.now() - ageMs).toISOString() };
  writeFileSync(join(slots, `${SLOT_PREFIX}other`), JSON.stringify(rec));
}

function run(args, extraEnv = {}, { held = 0, heldForMs = 0 } = {}) {
  const dir = mkdtempSync(join(tmpdir(), 'build-run-'));
  fakeCargo(dir);
  if (held) holdCores(dir, held, heldForMs);
  const env = {
    ...process.env, PATH: `${dir}${delimiter}${process.env.PATH}`, CLAUDE_KIT_BUG_STORE: join(dir, 'no-kit-store'),
    CLAUDE_KIT_BUILD_SLOT_DIR: join(dir, 'slots'), CLAUDE_KIT_BUILD_BUDGET_FILE: join(dir, 'budget.json'), CLAUDE_KIT_REAP_STAMP_DIR: join(dir, 'state'),
    CLAUDE_KIT_PHYSICAL_CORES: String(PHYSICAL), CLAUDE_KIT_GAME_RUNNING: '0', CLAUDE_KIT_BUILD_MAX_WAIT_S: '5', CLAUDE_KIT_COMMIT_FREE_BYTES: String(PLENTY_OF_MEMORY), ...extraEnv,
  };
  if (!(HELD_ENV in extraEnv)) delete env[HELD_ENV];
  try {
    const r = spawnSync(process.execPath, [RUNNER, 'cargo', ...args], { env, cwd: dir, encoding: 'utf8' });
    return { ...r, seen: r.stdout.trim().startsWith('{') ? JSON.parse(r.stdout.trim()) : null, slotsMade: existsSync(join(dir, 'slots')) };
  } finally { rmSync(dir, { recursive: true, force: true }); }
}

test('jobs flags: the largest request is read and every value above the cores is cut', () => {
  assert.equal(requestedJobs(['test', '-j', '15', '--', '--test-threads=32']), 15);
  assert.equal(requestedJobs(['build']), null);
  assert.deepEqual(clampJobs(['test', '-j', '24', '--jobs=30', '-j3', '-p', 'x'], 14), ['test', '-j', '14', '--jobs=14', '-j3', '-p', 'x']);
});

test('jobs flags: tokens after `--` are the test binary\'s and never count as compile cores', () => {
  assert.equal(requestedJobs(['test', '-p', 'x', '--test', 'y', '--', '--nocapture', '--test-threads=1']), null);
  assert.equal(requestedJobs(['test', '--', '--test-threads', '1']), null);
  assert.equal(requestedJobs(['test', '-j', '8', '--', '--test-threads=1']), 8);
  assert.equal(requestedJobs(['nextest', 'run', '--test-threads', '4']), 4);
  const after = ['test', '-j', '24', '--', '--test-threads=32', '-j', '99'];
  assert.deepEqual(clampJobs(after, 14), ['test', '-j', '14', '--', '--test-threads=32', '-j', '99']);
});

test('requestedCores: a composed command with a test-thread count after `--` falls back to the jobs given', () => {
  assert.equal(requestedCores('cargo test -p x -- --test-threads=1', 14), 14);
  assert.equal(requestedCores('cargo test -j 6 -p x -- --test-threads=1', 14), 6);
});

test('classify: builds are gated, a run keeps its program out of the hold, info and fmt pass', () => {
  assert.deepEqual(classify('cargo', ['test', '-p', 'x'], tmpdir()), { gated: true, runs: false, tests: true, sub: 'test' });
  assert.equal(classify('cargo', ['build', '-p', 'x', '--bin', 'probe'], tmpdir()).tests, false, 'a build has no run phase');
  assert.equal(classify('cargo', ['check'], tmpdir()).tests, false);
  assert.equal(classify('cargo-nextest', ['run'], tmpdir()).tests, true);
  assert.equal(classify('cargo', ['r'], tmpdir()).runs, true);
  assert.equal(classify('cargo', ['+nightly', 'check'], tmpdir()).gated, true);
  assert.equal(classify('cargo', ['fmt'], tmpdir()).gated, false);
  assert.equal(classify('cargo', ['--version'], tmpdir()).gated, false);
  assert.equal(classify('cargo-ndk', ['-t', 'arm64-v8a', 'build'], tmpdir()).gated, true);
});

test('findReal skips the shim directory', () => {
  const dir = mkdtempSync(join(tmpdir(), 'build-find-'));
  fakeCargo(dir);
  try {
    assert.equal(findReal('cargo', { PATH: dir }, dir), null);
    assert.ok(findReal('cargo', { PATH: dir }, join(dir, 'elsewhere')));
  } finally { rmSync(dir, { recursive: true, force: true }); }
});

test('a project -j 24 reaches cargo as the budget, with every thread setting cut to it', () => {
  const r = run(['test', '-j', '24']);
  assert.equal(r.status, 0, r.stderr);
  assert.deepEqual(withoutCopyRunner(r.seen.args), ['test', '-j', String(BUDGET)]);
  assert.deepEqual([r.seen.jobs, r.seen.test, r.seen.nextest], [String(BUDGET), String(BUDGET), String(BUDGET)]);
  assert.ok(r.seen.held, 'the child is marked as holding cores, so nested tools pass through');
});

test('a test thread count after `--` is the test binary\'s: the build still gets the budget and the arguments arrive as written', () => {
  const r = run(['test', '-p', 'x', '--test', 'y', '--', '--nocapture', '--test-threads=1']);
  assert.equal(r.status, 0, r.stderr);
  assert.deepEqual(withoutCopyRunner(r.seen.args), ['test', '-p', 'x', '--test', 'y', '--', '--nocapture', '--test-threads=1']);
  assert.equal(r.seen.args[0] === '--config', process.platform === 'win32', 'KIT-T1677: on Windows a held cargo test carries the copy runner');
  assert.equal(r.seen.jobs, String(BUDGET));
  assert.doesNotMatch(r.stderr, /asked for 1 cores/);
});

test('a manifest path into a workspace with its own .cargo warns on stderr and names the cd that loads it', () => {
  const ws = mkdtempSync(join(tmpdir(), 'build-ws-'));
  mkdirSync(join(ws, '.cargo'));
  writeFileSync(join(ws, '.cargo', 'config.toml'), '[build]\njobs = 24\n');
  writeFileSync(join(ws, 'Cargo.toml'), '[workspace]\n');
  try {
    const r = run(['test', '-p', 'x', '--manifest-path', join(ws, 'Cargo.toml')]);
    assert.equal(r.status, 0, r.stderr);
    assert.match(r.stderr, /--manifest-path reaches into .*build-ws-.*will not load/);
    assert.match(r.stderr, /Run it from that workspace: cd .*build-ws-.* && cargo/);
    assert.doesNotMatch(run(['test', '-p', 'x']).stderr, /manifest-path/);
  } finally { rmSync(ws, { recursive: true, force: true }); }
});

test('KIT-T1709: on Windows a held cargo run carries the copy runner, a cargo build never does', () => {
  const runs = run(['run', '--bin', 'probe']);
  assert.equal(runs.status, 0, runs.stderr);
  assert.equal(runs.seen.args.includes('--config'), process.platform === 'win32');
  assert.deepEqual(withoutCopyRunner(runs.seen.args), ['run', '--bin', 'probe']);
  assert.equal(run(['build']).seen.args.includes('--config'), false);
});

test('a running game cuts the budget the build gets', () => {
  const r = run(['build'], { CLAUDE_KIT_GAME_RUNNING: '1' });
  assert.equal(r.seen.jobs, String(GAME_BUDGET));
});

test('a build with no -j runs on the whole budget, never the machine\'s logical cores', () => {
  assert.equal(run(['check']).seen.jobs, String(BUDGET));
});

const OTHER_HOLDS_ROOM_FOR_SIX = 8;
const QUEUE_WAIT_S = '2';

test('KIT-T1017: a plain build that finds fewer cores free than it wants runs capped to them and says so', () => {
  const r = run(['test', '-p', 'x'], {}, { held: OTHER_HOLDS_ROOM_FOR_SIX });
  assert.equal(r.status, 0, r.stderr);
  assert.equal(r.seen.jobs, String(BUDGET - OTHER_HOLDS_ROOM_FOR_SIX));
  assert.match(r.stderr, /asked for \d+ cores, running on 6/);
});

test('KIT-T1017: a build that never gets cores does not run and exits non-zero naming why', () => {
  const r = run(['test', '-p', 'x'], { CLAUDE_KIT_BUILD_MAX_WAIT_S: QUEUE_WAIT_S }, { held: BUDGET });
  assert.notEqual(r.status, 0, 'a build that did not run must not read as a pass');
  assert.equal(r.seen, null, 'cargo was not started');
  assert.match(r.stderr, /not started/);
  assert.match(r.stderr, new RegExp(`queued for ${BUDGET} cores \\(budget ${BUDGET}\\)`), 'the queue message names the cores the build can get, never more than the budget');
  assert.match(r.stderr, new RegExp(`waits up to ${QUEUE_WAIT_S} s for them`), 'the queue message says how long the build may wait (KIT-T2065)');
});

test('KIT-T1031: the exit-75 message names who holds the cores, the root and for how long', () => {
  const r = run(['test', '-p', 'x'], { CLAUDE_KIT_BUILD_MAX_WAIT_S: QUEUE_WAIT_S }, { held: BUDGET, heldForMs: 90000 });
  assert.equal(r.status, 75);
  assert.match(r.stderr, new RegExp(`held by pid ${process.pid} on ${BUDGET} cores for (9\\d)s, root \\S+.*, job other build`));
});

const lastLine = (text) => text.trim().split('\n').at(-1);

test('KIT-T2170: a build that did not run says so on the last line, as an error, and exits non-zero', () => {
  const queued = run(['build'], { CLAUDE_KIT_BUILD_MAX_WAIT_S: QUEUE_WAIT_S }, { held: BUDGET });
  assert.equal(queued.status, 75);
  assert.match(lastLine(queued.stderr), /^error: \[build-budget\] NOT BUILT: still queued after \d+s, not started.*the OLD one/);
});

test('KIT-T2170: a target folder in an enclosing tree is refused with the same last line; one inside the workspace builds', () => {
  const tree = mkdtempSync(join(tmpdir(), 'build-tree-'));
  const workspace = join(tree, 'rust');
  mkdirSync(join(tree, '.git'));
  mkdirSync(workspace);
  writeFileSync(join(workspace, 'Cargo.lock'), '');
  fakeCargo(tree);
  const env = {
    ...process.env, PATH: `${tree}${delimiter}${process.env.PATH}`, CLAUDE_KIT_BUG_STORE: join(tree, 'no-kit-store'), CLAUDE_KIT_GAME_RUNNING: '0',
    CLAUDE_KIT_BUILD_SLOT_DIR: join(tree, 'slots'), CLAUDE_KIT_REAP_STAMP_DIR: join(tree, 'state'), CLAUDE_KIT_BUILD_BUDGET_FILE: join(tree, 'budget.json'), CLAUDE_KIT_PHYSICAL_CORES: String(PHYSICAL), CLAUDE_KIT_COMMIT_FREE_BYTES: String(PLENTY_OF_MEMORY),
  };
  delete env[HELD_ENV];
  const build = (target) => spawnSync(process.execPath, [RUNNER, 'cargo', 'build', '--target-dir', target], { env, cwd: workspace, encoding: 'utf8' });
  try {
    const outside = build(join(tree, 'target'));
    assert.equal(outside.status, 64, outside.stderr);
    assert.match(lastLine(outside.stderr), /^error: \[build-budget\] NOT BUILT: the target folder was refused/);
    assert.equal(build(join(workspace, 'target')).status, 0);
  } finally { rmSync(tree, { recursive: true, force: true }); }
});

test('KIT-T1031: a build starts on a small slice beside a hold past the 5-minute ceiling', () => {
  const r = run(['test', '-p', 'x'], {}, { held: BUDGET, heldForMs: LONG_HOLD_MS + 1000 });
  assert.equal(r.status, 0, r.stderr);
  assert.equal(r.seen.jobs, String(MIN_ELASTIC_GRANT));
});

test('KIT-T1031: a hold under the ceiling gives the build no slice', () => {
  const r = run(['test', '-p', 'x'], { CLAUDE_KIT_BUILD_MAX_WAIT_S: QUEUE_WAIT_S }, { held: BUDGET, heldForMs: LONG_HOLD_MS - 60000 });
  assert.equal(r.status, 75);
  assert.equal(r.seen, null);
});

test('KIT-T1677 withCopyRunner: on Windows the copy runner goes after a +toolchain; off Windows or beside another runner, the args are untouched', () => {
  const home = mkdtempSync(join(tmpdir(), 'cargo-home-'));
  const cwd = mkdtempSync(join(tmpdir(), 'copy-runner-'));
  const win = { cwd, env: {}, platform: 'win32', home };
  const added = withCopyRunner(['+stable', 'test', '-p', 'x'], win);
  assert.deepEqual([added[0], added[1], added.slice(3)], ['+stable', '--config', ['test', '-p', 'x']]);
  assert.match(added[2], /^target\.'cfg\(windows\)'\.runner=\['[^']+node[^']*','[^']+test-exe-copy\.mjs'\]$/);
  assert.deepEqual(withCopyRunner(['test'], { ...win, platform: 'linux' }), ['test'], 'off Windows nothing changes');
  assert.deepEqual(withCopyRunner(['test'], { ...win, env: { CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUNNER: 'wine' } }), ['test'], 'a runner variable wins');
  assert.deepEqual(withCopyRunner(['--config', 'target.x.runner="y"', 'test'], win), ['--config', 'target.x.runner="y"', 'test'], 'a runner argument wins');
  mkdirSync(join(cwd, '.cargo'));
  writeFileSync(join(cwd, '.cargo', 'config.toml'), "[target.x86_64-pc-windows-msvc]\nrunner = 'my-runner'\n");
  assert.deepEqual(withCopyRunner(['test'], win), ['test'], 'a runner in a cargo config file wins');
  rmSync(home, { recursive: true, force: true });
  rmSync(cwd, { recursive: true, force: true });
});

test('KIT-T1677 copyName: the per-run copy sits beside the test binary, same extension', () => {
  assert.equal(copyName(join('t', 'debug', 'deps', 'street_census-0f1e.exe'), '7-x'), join('t', 'debug', 'deps', 'street_census-0f1e.kitrun-7-x.exe'));
});

test('a build that does not compile, and a tool a build started, pass untouched without taking cores', () => {
  const tree = run(['tree', '-j', '24']);
  assert.deepEqual(tree.seen.args, ['tree', '-j', '24']);
  assert.equal(tree.slotsMade, false);
  const nested = run(['test', '-j', '24'], { [HELD_ENV]: '1' });
  assert.deepEqual(nested.seen.args, ['test', '-j', '24']);
});

test('KIT-T1550: starting a .cmd wrapper raises no deprecation warning, however many times it starts', () => {
  const strict = run(['--version', 'a b'], { NODE_OPTIONS: '--throw-deprecation' });
  assert.equal(strict.status, 0, strict.stderr);
  assert.doesNotMatch(strict.stderr, /DEP0190/);
  assert.deepEqual(strict.seen.args, ['--version', 'a b']);
});

test('KIT-T1550: a tool that cannot be started is named and exits 126, not silently', () => {
  const dir = mkdtempSync(join(tmpdir(), 'build-run-bad-'));
  const bad = join(dir, process.platform === 'win32' ? 'cargo.exe' : 'cargo');
  writeFileSync(bad, 'not a program');
  if (process.platform !== 'win32') chmodSync(bad, 0o755);
  try {
    const r = spawnSync(process.execPath, [RUNNER, 'cargo', '--version'], { env: { ...process.env, PATH: `${dir}${delimiter}${process.env.PATH}`, CLAUDE_KIT_BUG_STORE: join(dir, 'none') }, cwd: dir, encoding: 'utf8' });
    assert.equal(r.status, 126);
    assert.match(r.stderr, /NOT BUILT: could not start .*cargo/);
  } finally { rmSync(dir, { recursive: true, force: true }); }
});
