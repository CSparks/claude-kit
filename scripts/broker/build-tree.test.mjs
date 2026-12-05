// build-tree.test.mjs — the process-tree walk ends on a parent cycle, and a failing phase poll never reaches the build (KIT-T1777).

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { treeOf } from './build-progress.mjs';
import { phaseWatch } from './build-phase.mjs';

const row = (pid, ppid) => ({ pid, ppid, name: `p${pid}.exe`, cpuMs: 0 });
const pids = (rows) => rows.map((r) => r.pid).sort((a, b) => a - b);

test('treeOf: the root and its descendants, each once', () => {
  assert.deepEqual(pids(treeOf([row(1, 0), row(2, 1), row(3, 2), row(4, 1), row(9, 8)], 1)), [1, 2, 3, 4]);
  assert.deepEqual(treeOf([row(2, 1)], 1), []);
});

test('treeOf: a parent cycle (A -> B -> A) ends with each pid once', () => {
  assert.deepEqual(pids(treeOf([row(1, 2), row(2, 1)], 1)), [1, 2]);
  assert.deepEqual(pids(treeOf([row(1, 2), row(2, 1), row(3, 2)], 2)), [1, 2, 3]);
});

test('treeOf: a self-parented pid is listed once', () => {
  assert.deepEqual(pids(treeOf([row(1, 1), row(2, 1)], 1)), [1, 2]);
});

test('phaseWatch.poll: a throwing process list is reported once and never thrown', () => {
  const written = [];
  const real = process.stderr.write;
  process.stderr.write = (chunk) => { written.push(String(chunk)); return true; };
  try {
    let at = 0;
    const watch = phaseWatch({ slot: { granted: 4, update() {} }, pid: 1, list: () => { throw new RangeError('Invalid array length'); }, now: () => (at += 10_000), pollMs: 1 });
    for (let i = 0; i < 3; i++) assert.doesNotThrow(() => watch.poll());
  } finally { process.stderr.write = real; }
  assert.equal(written.length, 1);
  assert.match(written[0], /phase poll failed.*Invalid array length/);
});
