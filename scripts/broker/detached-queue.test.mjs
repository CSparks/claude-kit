// detached-queue.test.mjs — a `builds --run` keeps its place in the build queue until its own limit, and the time it waits is
// not counted against that limit (KIT-T1804). A foreground cargo call keeps the short wait of build-run.mjs.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { hostname, tmpdir } from 'node:os';
import { delimiter, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { describeRun, startRun, waitRun } from './detached-run.mjs';
import { SLOT_PREFIX } from './build-slot-store.mjs';

const QUEUE_MODULE = fileURLToPath(new URL('./queue-timeout.mjs', import.meta.url)).replace(/\\/g, '/');
const PHYSICAL = 16;
const PLENTY_OF_MEMORY = 2 ** 40;
const FOREGROUND_WAIT_S = '1';
const RUN_LIMIT_S = 8;
const HOLD_MS = 3500;

function checkout() {
  const root = mkdtempSync(join(tmpdir(), 'dq-'));
  execFileSync('git', ['init', '-q'], { cwd: root });
  mkdirSync(join(root, '.ai'));
  return root;
}
const script = (root, body) => {
  const file = join(root, `s${Math.random().toString(36).slice(2, 6)}.mjs`);
  writeFileSync(file, body);
  return `node "${file.replace(/\\/g, '/')}"`;
};
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

function fakeCargo(dir) {
  const probe = join(dir, 'probe.mjs');
  writeFileSync(probe, "console.log('fake cargo ran');");
  const win = process.platform === 'win32';
  const file = join(dir, win ? 'cargo.cmd' : 'cargo');
  writeFileSync(file, win ? `@"${process.execPath}" "${probe}" %*\r\n` : `#!/bin/sh\nexec "${process.execPath}" "${probe}" "$@"\n`);
  if (!win) chmodSync(file, 0o755);
}

function withEnv(values, fn) {
  const saved = Object.keys(values).map((k) => [k, process.env[k]]);
  Object.assign(process.env, values);
  const restore = () => saved.forEach(([k, v]) => { if (v === undefined) delete process.env[k]; else process.env[k] = v; });
  return Promise.resolve(fn()).finally(restore);
}

test('the time a run waits in the queue is not counted against its limit', async () => {
  const root = checkout();
  const body = `import { markWaiting, clearWaiting } from 'file:///${QUEUE_MODULE}'; markWaiting(); await new Promise((r) => setTimeout(r, ${HOLD_MS})); clearWaiting(); await new Promise((r) => setTimeout(r, 500));`;
  const record = startRun({ command: script(root, body), cwd: root, root, limitS: 2 });
  const ended = waitRun(root, record.id, { capS: 30 });
  assert.equal(ended.status, 'ended', 'waited 3.5 s, ran 0.5 s: inside a 2 s limit');
  assert.ok(ended.waitedS >= 3, `the record carries the queue wait (${ended.waitedS})`);
  assert.match(describeRun(ended), /queued \d+ s, not counted in the limit/);
});

test('a run still past its limit while NOT waiting is stopped (control)', () => {
  const root = checkout();
  const record = startRun({ command: script(root, 'setTimeout(() => {}, 60000);'), cwd: root, root, limitS: 2 });
  assert.equal(waitRun(root, record.id, { capS: 30 }).status, 'timeout');
});

test('the build queue wait of the run\'s own builds is its limit, whatever the caller set', async () => {
  const root = checkout();
  await withEnv({ CLAUDE_KIT_BUILD_MAX_WAIT_S: FOREGROUND_WAIT_S }, () => {
    const record = startRun({ command: script(root, 'console.log(`wait=${process.env.CLAUDE_KIT_BUILD_MAX_WAIT_S}`);'), cwd: root, root, limitS: 90 });
    waitRun(root, record.id, { capS: 30 });
    assert.match(readFileSync(record.out, 'utf8'), /wait=90/);
  });
});

test('a detached cargo behind a folder lock held past the foreground wait starts when the lock frees', async () => {
  const root = checkout();
  fakeCargo(root);
  const slots = join(root, 'slots');
  const target = join(root, 'tgt');
  mkdirSync(slots, { recursive: true });
  const lock = join(slots, `${SLOT_PREFIX}cold-compile`);
  writeFileSync(lock, JSON.stringify({ pid: process.pid, host: hostname(), jobs: 2, label: 'first-time compile', cwd: root, targetDir: target, ts: new Date().toISOString() }));
  const env = {
    PATH: `${root}${delimiter}${process.env.PATH}`, CLAUDE_KIT_BUILD_SLOT_DIR: slots, CLAUDE_KIT_BUILD_BUDGET_FILE: join(root, 'budget.json'),
    CLAUDE_KIT_PHYSICAL_CORES: String(PHYSICAL), CLAUDE_KIT_GAME_RUNNING: '0', CLAUDE_KIT_COMMIT_FREE_BYTES: String(PLENTY_OF_MEMORY),
    CARGO_TARGET_DIR: target, CLAUDE_KIT_BUILD_MAX_WAIT_S: FOREGROUND_WAIT_S,
  };
  await withEnv(env, async () => {
    const record = startRun({ command: 'cargo check -p x', cwd: root, root, limitS: RUN_LIMIT_S });
    await sleep(HOLD_MS);
    assert.equal(readFileSync(record.out, 'utf8').includes('fake cargo ran'), false, 'still queued behind the lock');
    rmSync(lock, { force: true });
    const ended = waitRun(root, record.id, { capS: 40 });
    assert.equal(ended.status, 'ended', describeRun(ended));
    assert.equal(ended.exit, 0);
    assert.match(readFileSync(record.out, 'utf8'), /fake cargo ran/);
    assert.ok(ended.waitedS >= 3, `the wait is recorded apart from the run (${ended.waitedS})`);
  });
  assert.equal(existsSync(lock), false);
});
