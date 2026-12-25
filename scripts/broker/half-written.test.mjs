// half-written.test.mjs — a hold or write-window record read while its writer is still filling it is neither deleted
// nor, for a hold, ignored (KIT-T2301).

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, mkdirSync, mkdtempSync, rmSync, utimesSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { buildHoldConflict, describeHold } from '../../hooks/lib/build-write-hold.mjs';
import { describeHolder, formatSnapshot } from './build-status.mjs';
import { liveHolds } from './build-slot-store.mjs';
import { HALF_WRITTEN_MS } from './half-written.mjs';
import { blockingWindows } from './write-window.mjs';

const MS_PER_SECOND = 1000;

function withSlots(fn) {
  const dir = mkdtempSync(join(tmpdir(), 'half-written-'));
  process.env.CLAUDE_KIT_BUILD_SLOT_DIR = dir;
  try { return fn(dir); } finally { delete process.env.CLAUDE_KIT_BUILD_SLOT_DIR; rmSync(dir, { recursive: true, force: true }); }
}

function age(path, ms) {
  const then = (Date.now() - ms) / MS_PER_SECOND;
  utimesSync(path, then, then);
}

test('a young unreadable hold stays on disk and is held against another writer', () => withSlots((dir) => {
  const path = join(dir, 'slot-young');
  writeFileSync(path, '');
  const holds = liveHolds(dir);
  assert.deepEqual(holds, [{ name: 'slot-young', unreadable: true }]);
  assert.equal(existsSync(path), true);
  const file = join(dir, 'crate', 'Cargo.toml');
  assert.ok(buildHoldConflict({ file, writer: 'S1|a', holds }));
  for (const text of [describeHold(holds[0]), describeHolder(holds[0], 8), formatSnapshot({ physical: 10, reserve: 2, full: 8, budget: 8, game: false, holds, waiting: [] })]) {
    assert.match(text, /still being written \(slot-young\)/);
    assert.doesNotMatch(text, /undefined|NaN/);
  }
}));

test('an unreadable hold past its grace is deleted', () => withSlots((dir) => {
  const path = join(dir, 'slot-old');
  writeFileSync(path, '{"pid":');
  age(path, 2 * HALF_WRITTEN_MS);
  assert.deepEqual(liveHolds(dir), []);
  assert.equal(existsSync(path), false);
}));

test('an unreadable write window is kept while young and deleted after', () => withSlots((dir) => {
  mkdirSync(join(dir, 'windows'));
  const young = join(dir, 'windows', 'young.json');
  const old = join(dir, 'windows', 'old.json');
  writeFileSync(young, '');
  writeFileSync(old, '');
  age(old, 2 * HALF_WRITTEN_MS);
  assert.deepEqual(blockingWindows({ scope: [dir], writer: 'S1|a' }), []);
  assert.deepEqual([existsSync(young), existsSync(old)], [true, false]);
}));
