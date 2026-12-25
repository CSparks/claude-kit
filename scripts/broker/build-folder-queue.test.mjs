// build-folder-queue.mjs — `cmake --build` runs of one build folder take turns, runs of different folders do not (KIT-T2312).
// The builds are fake: a script named `cmake` that logs when it enters and leaves.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { chmodSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { buildFolders } from './build-folder-queue.mjs';
import { describeRun, readRun, startRun, waitRun } from './detached-run.mjs';

process.env.CLAUDE_KIT_BUILD_SLOT_DIR = mkdtempSync(join(tmpdir(), 'bfq-slot-'));

const slash = (p) => p.replace(/\\/g, '/');
const msys = (p) => slash(p).replace(/^([A-Za-z]):/, (_, d) => `/${d.toLowerCase()}`);

function checkout() {
  const root = mkdtempSync(join(tmpdir(), 'bfq-'));
  execFileSync('git', ['init', '-q'], { cwd: root });
  for (const dir of ['build', 'other', 'fake tools (x86)']) mkdirSync(join(root, dir));
  const cmake = join(root, 'fake tools (x86)', 'cmake');
  // cmake --build <dir> <name> <seconds> [<name it waits to see enter>]
  writeFileSync(cmake, [
    '#!/bin/sh',
    `log="${slash(root)}/builds.log"`,
    'echo "in $3" >> "$log"',
    'if [ -n "$5" ]; then n=0; until grep -q "in $5" "$log"; do n=$((n+1)); [ $n -gt 100 ] && exit 9; sleep 0.1; done; fi',
    'sleep "$4"',
    'echo "out $3" >> "$log"',
    '',
  ].join('\n'));
  chmodSync(cmake, 0o755);
  return { root, cmake: slash(cmake), log: () => readFileSync(join(root, 'builds.log'), 'utf8').trim().split('\n') };
}

const until = (what) => {
  for (let i = 0; i < 100; i++) {
    const found = what();
    if (found) return found;
    Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 100);
  }
  return null;
};

test('one folder is one key, however the folder and the cmake path are written; other folders are not', () => {
  const { root, cmake } = checkout();
  const keys = (command, cwd = root) => buildFolders(command, cwd).map((f) => f.key);
  const [one] = keys(`"${cmake}" --build build --config Debug`);
  const same = [
    `'${msys(cmake)}' --build ./build/`,
    `cmake.exe --build "${join(root, 'build')}" -- -m`,
    `cd "${msys(root)}" && timeout 160 cmake --build build 2>&1 | tail -5`,
    `bash -c "cmake --build build"`,
    `"${cmake.replace(/\//g, '\\')}" --build "${msys(join(root, 'build'))}"`,
  ];
  for (const command of same) assert.deepEqual(keys(command), [one], command);
  assert.deepEqual(keys('cd build && cmake --build .'), [one]);
  assert.notEqual(keys('cmake --build other')[0], one);
  assert.equal(keys('cmake --build build && cmake --build other').length, 2);
  assert.notDeepEqual(keys('cmake --build --preset a'), keys('cmake --build --preset b'));
  for (const command of ['cmake -B build -S .', 'echo "cmake --build build"', 'ctest --test-dir build', 'ls build']) assert.deepEqual(keys(command), [], command);
});

test('two builds of one folder take turns; the waiting one says what for and its limit does not count the wait', () => {
  const { root, cmake, log } = checkout();
  const first = startRun({ command: `"${cmake}" --build build first 6`, cwd: root, root });
  assert.ok(until(() => { try { return log().includes('in first'); } catch { return false; } }), 'the first build started');
  const second = startRun({ command: `cd "${msys(root)}" && '${msys(cmake)}' --build ./build second 1`, cwd: root, root, limitS: 4 });
  const waiting = until(() => { const r = readRun(root, second.id); return r?.waitingFor ? r : null; });
  assert.ok(waiting, 'the second run waits');
  assert.match(describeRun(waiting), new RegExp(`waiting for build folder .*/build, held by run ${first.id}`));
  const ended = waitRun(root, second.id, { capS: 40 });
  assert.equal(ended.status, 'ended', describeRun(ended));
  assert.equal(ended.exit, 0);
  assert.ok(ended.waitedS >= 3, `waited ${ended.waitedS} s`);
  assert.equal(ended.waitingFor, undefined);
  assert.deepEqual(log(), ['in first', 'out first', 'in second', 'out second']);
  assert.match(readFileSync(ended.out, 'utf8'), /\[builds\] waiting for build folder[\s\S]*\[builds\] build folder free/);
});

test('builds of two folders run side by side', () => {
  const { root, cmake, log } = checkout();
  const a = startRun({ command: `"${cmake}" --build build a 0 b`, cwd: root, root });
  const b = startRun({ command: `"${cmake}" --build other b 0 a`, cwd: root, root });
  for (const run of [a, b]) {
    const ended = waitRun(root, run.id, { capS: 40 });
    assert.equal(ended.exit, 0, describeRun(ended));
    assert.equal(ended.waitedS, undefined);
  }
  assert.equal(log().length, 4);
});
