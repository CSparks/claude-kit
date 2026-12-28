// test-exe-copy.mjs (KIT-T1677, KIT-T1709): the built exe a held `cargo test` or `cargo run` starts is never the file that runs, so a
// writer's rebuild of it is not locked out. Run: node --test scripts/broker/test-exe-copy.test.mjs
import { test } from 'node:test';
import '../../hooks/lib/under-test.mjs';
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { copyFileSync, existsSync, mkdtempSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { basename, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { COPY_RUNNER_SUBS, builtName } from './test-exe-copy.mjs';

const RUNNER = fileURLToPath(new URL('./test-exe-copy.mjs', import.meta.url));
const STARTED_WITHIN_MS = 10000;
const HOLD_MS = 1500;
const sleepMs = (ms) => Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, ms);

test('cargo test and cargo run both start the built exe as a copy', () => {
  assert.ok(COPY_RUNNER_SUBS.has('test'));
  assert.ok(COPY_RUNNER_SUBS.has('run'));
  assert.ok(!COPY_RUNNER_SUBS.has('build'));
});

test('a running copy still reads as its built game for the build budget', () => {
  assert.equal(builtName('stiletto.kitrun-1234-lx9.exe'), 'stiletto');
  assert.equal(builtName('stiletto.exe'), 'stiletto');
  assert.equal(builtName('stiletto-editor'), 'stiletto-editor');
  assert.equal(builtName('street_census-0f1e.kitrun-7-x.exe'), 'street_census-0f1e');
});

test('negative control: a running exe is locked against a rewrite', { skip: process.platform !== 'win32' }, async () => {
  const dir = mkdtempSync(join(tmpdir(), 'exe-lock-'));
  try {
    const built = join(dir, 'probe.exe');
    copyFileSync(process.execPath, built);
    const marker = join(dir, 'started');
    const running = spawn(built, ['-e', `require('fs').writeFileSync(process.argv[1], '1'); setTimeout(() => {}, ${HOLD_MS})`, marker], { stdio: 'ignore' });
    const ended = new Promise((done) => running.on('exit', done));
    const deadline = Date.now() + STARTED_WITHIN_MS;
    while (!existsSync(marker) && Date.now() < deadline) sleepMs(50);
    assert.throws(() => writeFileSync(built, 'a rebuilt exe'), 'the exe run in place is locked');
    await ended;
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test('the runner keeps the built exe free while its copy runs, returns the copy\'s exit code and removes the copy', { skip: process.platform !== 'win32' }, async () => {
  const dir = mkdtempSync(join(tmpdir(), 'exe-copy-'));
  try {
    const built = join(dir, 'probe.exe');
    copyFileSync(process.execPath, built);
    const marker = join(dir, 'started');
    const program = `require('fs').writeFileSync(process.argv[1], '1'); setTimeout(() => process.exit(7), ${HOLD_MS})`;
    const runner = spawn(process.execPath, [RUNNER, built, '-e', program, marker], { stdio: 'ignore' });
    const ended = new Promise((done) => runner.on('exit', done));
    const deadline = Date.now() + STARTED_WITHIN_MS;
    while (!existsSync(marker) && Date.now() < deadline) sleepMs(50);
    assert.ok(existsSync(marker), 'the copy started');
    assert.doesNotThrow(() => writeFileSync(built, 'a rebuilt exe'), 'the built exe is not locked by the running copy');
    assert.equal(await ended, 7);
    assert.deepEqual(readdirSync(dir).filter((n) => n.includes('.kitrun-')), [], `the copy is gone: ${readdirSync(dir).map((n) => basename(n)).join(', ')}`);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});
