// merge-queued.test.mjs — which queued builds one compile may serve, and the runner end to end with a fake cargo: the merged call
// comes first, its output and exit code stay out of the build's own, and a switch ends it.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { hostname, tmpdir } from 'node:os';
import { delimiter, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { HELD_ENV } from './build-env.mjs';
import { SLOT_PREFIX } from './build-slot-store.mjs';
import { MERGE_ENV, MERGE_MAX_BUILDS, markServed, mergeMode, mergeRequest, mergedCall, notServed } from './merge-queued.mjs';

const RUNNER = fileURLToPath(new URL('./build-run.mjs', import.meta.url));
const CWD = mkdtempSync(join(tmpdir(), 'merge-crate-'));
const WHERE = { cwd: CWD, env: {}, targetDir: join(CWD, 'target') };
const PLENTY_OF_MEMORY = 2 ** 40;
const OWN_EXIT = 7;
const BROKEN_EXIT = 101;

const ask = (line, where = {}) => mergeRequest(line.split(' '), { ...WHERE, ...where });
const queued = (line, where) => ({ name: line, merge: ask(line, where) });
const merged = (own, ...lines) => mergedCall(ask(own), lines.map((line) => queued(line)));

test('test files and examples of one package go into one cargo build that keeps going past a broken one', () => {
  const call = merged('test -j 3 -p game --test aim -- --nocapture', 'build -p game --example review', 'test -p game --no-fail-fast --test kick a_name', 'run --package game --example drive');
  assert.deepEqual(call.args, ['build', '--keep-going', '-p', 'game', '--test', 'aim', '--test', 'kick', '--example', 'review', '--example', 'drive']);
  assert.equal(call.names.length, 3);
  assert.deepEqual(call.targets, { lib: false, bins: [], benches: [], tests: ['aim', 'kick'], examples: ['review', 'drive'] });
});

test('nothing merges across packages, features, profiles, platforms, manifests, folders or environments', () => {
  const own = 'test -p game --test aim';
  for (const other of [
    'test -p other --test kick', 'test --test kick', 'test -p game -p other --test kick', 'test -p game --features dev --test kick', 'test -p game --all-features --test kick',
    'test -p game --release --test kick', 'test -p game --profile fast --test kick', 'test -p game --target x --test kick', 'test -p game --manifest-path other/Cargo.toml --test kick',
  ]) assert.equal(merged(own, other), null, other);
  for (const where of [{ cwd: tmpdir() }, { targetDir: join(CWD, 'lane') }, { env: { RUSTFLAGS: '-g' } }, { env: { CARGO_PROFILE_DEV_DEBUG: '0' } }]) {
    assert.equal(mergedCall(ask(own), [queued('test -p game --test kick', where)]), null, JSON.stringify(where));
  }
  assert.equal(merged('test -p game --test aim -F dev', 'test --features dev --package game --test kick').names.length, 1, 'the same words in another order do merge');
  assert.equal(mergedCall(ask(own), [queued('test -p game --test kick', { env: { CARGO_BUILD_JOBS: '3', RUST_TEST_THREADS: '2' } })]).names.length, 1, 'a core count shapes no output');
});

test('checks merge only with checks', () => {
  assert.deepEqual(merged('check -p game --test aim', 'check -p game --example review').args, ['check', '--keep-going', '-p', 'game', '--test', 'aim', '--example', 'review']);
  assert.equal(merged('check -p game --test aim', 'test -p game --test kick'), null);
  assert.equal(merged('test -p game --test aim', 'check -p game --test kick'), null);
});

test('a build that is not plainly a choice of test files and examples never merges', () => {
  for (const line of [
    'test -p game --lib', 'test -p game', 'test -p game --lib --test aim', 'build -p game --bin game', 'build -p game --bins --example review', 'test -p game --tests', 'check -p game --all-targets',
    'bench -p game --bench b', 'nextest run --test aim', '+nightly test --test aim', 't --test aim', 'test -p game --test', 'test -p game --test --release', 'test -p game --test a*', 'test --test aim --unknown', 'build --example review stray', 'test --test aim --config x=1',
  ]) assert.equal(ask(line), null, line);
  assert.equal(ask('test -p game --test aim', { targetDir: '' }), null, 'an unknown target folder');
});

test('a build nobody adds a target to, a ticket without a request, and the cap', () => {
  assert.equal(merged('test -p game --test aim', 'test -p game --test aim other_name'), null, 'the same target compiles once anyway');
  assert.equal(mergedCall(ask('test -p game --test aim'), [{ name: 'older kit' }]), null);
  assert.equal(mergedCall(null, [queued('test -p game --test aim')]), null);
  const many = Array.from({ length: MERGE_MAX_BUILDS + 3 }, (_, i) => `test -p game --test t${i}`);
  assert.equal(merged('test -p game --test aim', ...many).targets.tests.length, MERGE_MAX_BUILDS + 1);
});

test('a queued build is compiled for once, and a name is kept only while its build waits', () => {
  const [a, b, c] = ['a', 'b', 'c'].map((name) => ({ name }));
  const { targetDir } = WHERE;
  assert.deepEqual(notServed(targetDir, [a, b]), [a, b], 'nothing on record');
  markServed(targetDir, ['a'], [a, b]);
  assert.deepEqual(notServed(targetDir, [a, b]), [b]);
  markServed(targetDir, ['c'], [b, c]);
  assert.deepEqual(notServed(targetDir, [a, b, c]), [a, b]);
});

test('a test profile of its own keeps the package out', () => {
  const dir = mkdtempSync(join(tmpdir(), 'merge-profile-'));
  try {
    writeFileSync(join(dir, 'Cargo.toml'), '[workspace]\n[profile.test]\nopt-level = 2\n');
    mkdirSync(join(dir, 'game'));
    assert.equal(ask('test --test aim', { cwd: join(dir, 'game') }), null);
  } finally { rmSync(dir, { recursive: true, force: true }); }
});

test('the switch: the environment wins, else the budget file, else on', () => {
  assert.equal(mergeMode({}, { merge: 'on' }), 'on');
  assert.equal(mergeMode({}, { merge: 'off' }), 'off');
  assert.equal(mergeMode({ [MERGE_ENV]: 'off' }, { merge: 'on' }), 'off');
  assert.equal(mergeMode({ [MERGE_ENV]: 'on' }, { merge: 'off' }), 'on');
});

// The fake cargo writes each call down with the targets the live hold names, and fails a merged call as a broken test file would.
const PROBE = `
import { appendFileSync, readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
const args = process.argv.slice(2);
if (args[0] === 'metadata') process.exit(1);
const slots = process.env.CLAUDE_KIT_BUILD_SLOT_DIR;
const hold = readdirSync(slots).filter((n) => n.startsWith('${SLOT_PREFIX}')).map((n) => JSON.parse(readFileSync(join(slots, n), 'utf8')))[0];
appendFileSync(join(process.cwd(), 'calls.txt'), JSON.stringify({ args, holdTests: hold?.targets?.tests }) + '\\n');
const mergedCall = args.includes('--keep-going');
console.log(mergedCall ? 'MERGED OUT' : 'OWN OUT');
console.error(mergedCall ? 'error: another writer\\'s test is broken' : 'OWN ERR');
process.exit(mergedCall ? ${BROKEN_EXIT} : ${OWN_EXIT});
`;

function runFront(line, waiting, extraEnv = {}, budget = {}, prepare = () => {}) {
  const dir = mkdtempSync(join(tmpdir(), 'merge-run-'));
  const win = process.platform === 'win32';
  const file = join(dir, win ? 'cargo.cmd' : 'cargo');
  writeFileSync(join(dir, 'probe.mjs'), PROBE);
  writeFileSync(file, win ? `@"${process.execPath}" "${join(dir, 'probe.mjs')}" %*\r\n` : `#!/bin/sh\nexec "${process.execPath}" "${join(dir, 'probe.mjs')}" "$@"\n`);
  if (!win) chmodSync(file, 0o755);
  writeFileSync(join(dir, 'budget.json'), JSON.stringify(budget));
  const targetDir = join(dir, 'target');
  const env = {
    ...process.env, PATH: `${dir}${delimiter}${process.env.PATH}`, CLAUDE_KIT_BUG_STORE: join(dir, 'no-kit-store'), CARGO_TARGET_DIR: targetDir,
    CLAUDE_KIT_BUILD_SLOT_DIR: join(dir, 'slots'), CLAUDE_KIT_BUILD_BUDGET_FILE: join(dir, 'budget.json'), CLAUDE_KIT_REAP_STAMP_DIR: join(dir, 'state'),
    CLAUDE_KIT_PHYSICAL_CORES: '16', CLAUDE_KIT_GAME_RUNNING: '0', CLAUDE_KIT_BUILD_MAX_WAIT_S: '5', CLAUDE_KIT_COMMIT_FREE_BYTES: String(PLENTY_OF_MEMORY), ...extraEnv,
  };
  for (const name of [HELD_ENV, 'CLAUDE_KIT_BUILD_WIDTH', ...(MERGE_ENV in extraEnv ? [] : [MERGE_ENV])]) delete env[name];
  mkdirSync(join(dir, 'slots', 'queue'), { recursive: true });
  waiting.forEach((asked, i) => {
    const merge = mergeRequest(asked.split(' '), { cwd: dir, env, targetDir });
    // Behind the build in front in the queue: a name sorts by arrival.
    writeFileSync(join(dir, 'slots', 'queue', `9${String(i).padStart(14, '0')}-${process.pid}-zzz`), JSON.stringify({ pid: process.pid, host: hostname(), label: asked, cwd: dir, jobs: 3, ts: new Date().toISOString(), targetDir, merge }));
  });
  prepare(targetDir);
  try {
    const r = spawnSync(process.execPath, [RUNNER, 'cargo', ...line.split(' ')], { env, cwd: dir, encoding: 'utf8' });
    const calls = existsSync(join(dir, 'calls.txt')) ? readFileSync(join(dir, 'calls.txt'), 'utf8').trim().split('\n').map((row) => JSON.parse(row)) : [];
    const log = join(targetDir, 'broker', 'merged-build.log');
    return { ...r, calls, log: existsSync(log) ? readFileSync(log, 'utf8') : '' };
  } finally { rmSync(dir, { recursive: true, force: true }); }
}

test('the build in front compiles for the queued one first, then runs as written with its own output and exit code', () => {
  const r = runFront('test -p game --test aim', ['build -p game --example review', 'test -p game --test kick']);
  assert.equal(r.calls.length, 2, r.stderr);
  assert.deepEqual(r.calls[0].args, ['build', '--keep-going', '-p', 'game', '--test', 'aim', '--test', 'kick', '--example', 'review']);
  assert.deepEqual(r.calls[0].holdTests, ['aim', 'kick'], 'the write guard sees every file the merged call reads');
  assert.deepEqual(r.calls[1].args.slice(-4), ['-p', 'game', '--test', 'aim']);
  assert.deepEqual(r.calls[1].holdTests, ['aim'], 'and only its own after it');
  assert.equal(r.status, OWN_EXIT, 'the broken target of another writer changes nothing here');
  assert.match(r.stdout, /OWN OUT/);
  assert.doesNotMatch(`${r.stdout}${r.stderr}`, /MERGED OUT|another writer's test is broken/);
  assert.match(r.stderr, /\[build-merge\] this build first compiles 3 test files and examples/);
  assert.match(r.log, /MERGED OUT[\s\S]*another writer's test is broken|another writer's test is broken[\s\S]*MERGED OUT/);
});

test('a fault of the merged step is said, and the build goes on without it', () => {
  const r = runFront('test -p game --test aim', ['test -p game --test kick'], {}, {}, (targetDir) => { mkdirSync(targetDir); writeFileSync(join(targetDir, 'broker'), 'a file where the folder should be'); });
  assert.equal(r.calls.length, 1, r.stderr);
  assert.equal(r.status, OWN_EXIT);
  assert.match(r.stderr, /\[build-merge\] nothing was compiled for the queued builds: /);
});

test('a ticket holds no value of the environment', () => {
  const secret = 'cio-not-a-real-token';
  assert.doesNotMatch(JSON.stringify(ask('test --test aim', { env: { CARGO_REGISTRY_TOKEN: secret } })), new RegExp(secret));
});

test('a build that cannot merge, a lone build and a switched off kit run their one command', () => {
  assert.equal(runFront('test -p game --lib', ['test -p game --test kick']).calls.length, 1);
  assert.equal(runFront('test -p game --test aim', []).calls.length, 1);
  assert.equal(runFront('test -p game --test aim', ['test -p game --test kick'], { [MERGE_ENV]: 'off' }).calls.length, 1);
  assert.equal(runFront('test -p game --test aim', ['test -p game --test kick'], {}, { merge: 'off' }).calls.length, 1);
});

test.after(() => rmSync(CWD, { recursive: true, force: true }));
