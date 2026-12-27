// outside-load.mjs — a heavy program no held build started is named beside the queue.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { outsideLines, outsideLoad, sampleOutside } from './outside-load.mjs';

const row = (pid, ppid, name, cpuMs) => ({ pid, ppid, name, cpuMs, cmd: '' });
const HELD = 10;
const before = [
  row(0, 0, 'System Idle Process', 0), row(HELD, 1, 'node.exe', 0), row(11, HELD, 'rustc.exe', 0),
  row(20, 1, 'module-ea38.exe', 5000), row(30, 1, 'chrome.exe', 0), row(31, 1, 'helper.exe', 0), row(32, 1, 'helper.exe', 0),
];
const after = [
  row(0, 0, 'System Idle Process', 9000), row(HELD, 1, 'node.exe', 10), row(11, HELD, 'rustc.exe', 4000),
  row(20, 1, 'module-ea38.exe', 18000), row(30, 1, 'chrome.exe', 900), row(31, 1, 'helper.exe', 1500), row(32, 1, 'helper.exe', 1000),
  row(40, 1, 'new.exe', 60000),
];

test('the heavy programs outside every held build are named, busiest first, one name added up', () => {
  assert.deepEqual(outsideLoad(before, after, 1000, [HELD]).map((f) => [f.name, f.pids, f.cores]), [
    ['module-ea38.exe', [20], 13], ['helper.exe', [31, 32], 2.5],
  ]);
});

test('a compiler under a held build is never outside; without that hold it is', () => {
  assert.ok(outsideLoad(before, after, 1000, []).some((f) => f.name === 'rustc.exe'));
});

test('two lists are taken and the time between them is measured, not assumed', () => {
  const lists = [before, after];
  let at = 0;
  const ownPids = () => { assert.equal(lists.length, 0, 'the holds are read after both lists'); return [HELD]; };
  const found = sampleOutside({ ownPids, list: () => lists.shift(), sleep: () => {}, now: () => (at += 2000) });
  assert.equal(found[0].cores, 6.5);
  assert.deepEqual(sampleOutside({ ownPids: () => [], list: () => [], sleep: () => {} }), []);
});

test('the lines name the program, its cores and its process, and nothing when none is heavy', () => {
  assert.match(outsideLines([{ name: 'a.exe', pids: [1, 2, 3, 4], cores: 13 }]).join('\n'), /13\.0 cores {2}a\.exe \(pid 1, 2, 3 and 1 more\)/);
  assert.deepEqual(outsideLines([]), []);
});
