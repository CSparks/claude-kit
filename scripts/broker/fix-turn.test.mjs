// fix-turn.test.mjs — while a crate is known not to compile, the edit of the file its error names goes before queued builds that
// asked earlier (KIT-D238): once a break, for at most FIX_TURN_S, never stopping a running build, and no other edit does.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { hostname, tmpdir } from 'node:os';
import { join } from 'node:path';
import { clearCovered, markBroken } from '../../hooks/lib/broken-crates.mjs';
import { acquireBuildSlot } from './build-slot.mjs';
import { SLOT_PREFIX } from './build-slot-store.mjs';
import { waitForBuild } from './build-wait.mjs';
import { parkedOn, startGate } from './build-window-gate.mjs';
import { FIX_TURN_S } from './fix-turn.mjs';
import { KIND, closeWindow, openWindow } from './write-window.mjs';

const BUILDER = 's|the-build-writer';
const FIXER = 's|the-fixer';
const TURN_MS = FIX_TURN_S * 1000;
const PROBES = { physicalCores: () => 10, commitFreeBytes: () => Infinity, gameRunning: () => false };

function broken(fn) {
  const dir = mkdtempSync(join(tmpdir(), 'fix-turn-'));
  const names = { CLAUDE_KIT_BUILD_SLOT_DIR: join(dir, 'slots'), CLAUDE_KIT_BUILD_BUDGET_FILE: join(dir, 'none.json'), CLAUDE_KIT_TURN_STATE: join(dir, 'state') };
  const saved = Object.fromEntries(Object.keys(names).map((k) => [k, process.env[k]]));
  Object.assign(process.env, names);
  const crate = join(dir, 'game');
  mkdirSync(join(crate, 'src'), { recursive: true });
  mkdirSync(join(dir, 'slots', 'queue'), { recursive: true });
  writeFileSync(join(crate, 'Cargo.toml'), '[package]\nname = "game"\n');
  const file = join(crate, 'src', 'keep.rs');
  const other = join(crate, 'src', 'other.rs');
  writeFileSync(join(crate, 'src', 'lib.rs'), 'mod keep;\nmod other;\n');
  writeFileSync(file, 'broken\n');
  writeFileSync(other, 'fine\n');
  const it = {
    dir, file, other, scope: [crate], asked: Date.now() - 60_000,
    mark: (now = Date.now()) => markBroken({ output: 'error[E0063]: missing field `x`\n --> src/keep.rs:33:5\n', files: [file], checker: BUILDER, trees: [dir], treeOf: () => dir, now }),
    waits: (which = file, now = Date.now()) => openWindow({ file: which, writer: FIXER, seconds: 600, kind: KIND.FREE, now }),
    ticket: { scope: [crate], writer: BUILDER, ts: new Date(Date.now() - 60_000).toISOString() },
  };
  const restore = () => {
    for (const [k, v] of Object.entries(saved)) if (v === undefined) delete process.env[k]; else process.env[k] = v;
    rmSync(dir, { recursive: true, force: true });
  };
  return (async () => { try { await fn(it); } finally { restore(); } })();
}

const parks = ({ ticket }, at = Date.now()) => parkedOn(ticket, at);

test('the edit of the file the error names goes before a build that asked earlier; without a known break it does not', () => broken((it) => {
  it.waits();
  assert.equal(parks(it), false, 'control: the earlier build goes first (KIT-D236)');
  it.mark();
  assert.equal(parks(it), true);
  assert.equal(parkedOn({ ...it.ticket, waitedOut: true }), true, 'a build that waited its cap yields too');
  assert.equal(startGate({ scope: it.scope, writer: BUILDER, asked: it.asked, capMs: 0 }).window().writer, FIXER);
  assert.equal(parkedOn({ ...it.ticket, writer: FIXER }), false, 'the writer\'s own build is not held by its own edit');
  assert.equal(parkedOn({ ...it.ticket, scope: [join(it.dir, 'another')] }), false, 'a build of another crate is not held');
}));

test('any other file of the broken crate keeps its place behind earlier builds', () => broken((it) => {
  it.mark();
  it.waits(it.other);
  assert.equal(parks(it), false);
}));

test('a real queued build starts once the fix has landed', () => broken((it) => {
  it.mark();
  let polls = 0;
  let edit = null;
  // The first reading of the budget comes after the build asked, so the edit begins later than the build.
  const gameRunning = () => { if (!edit) { Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 10); edit = it.waits(); } return false; };
  const slot = acquireBuildSlot('cargo check -p game', {
    jobs: 2, probes: { ...PROBES, gameRunning }, pollMs: 10, meta: { targetDir: join(it.dir, 'target'), scope: it.scope, writer: BUILDER },
    shouldCancel: () => { if (++polls === 5) writeFileSync(it.file, 'fixed\n'); return polls > 40; },
  });
  assert.equal(slot.cancelled, false);
  assert.equal(polls, 5, 'it waited for the edit and no longer');
  slot.release();
}));

test('a stale mark gives no turn: the file was changed since, the crate compiles again, or no check refreshed it', () => broken((it) => {
  it.mark();
  it.waits();
  writeFileSync(it.file, 'fixed by someone\n');
  assert.equal(parks(it), false, 'the bytes that failed are gone');
  writeFileSync(it.file, 'broken\n');
  clearCovered(it.scope);
  assert.equal(parks(it), false, 'a passing check cleared the mark');
  it.mark(Date.now() - 3 * 60 * 60 * 1000);
  assert.equal(parks(it), false, 'a mark older than two hours is dropped');
}));

test('an edit that never comes costs the queue one turn, however often the writer asks or the same failure is seen', () => broken((it) => {
  const start = Date.now();
  it.mark(start);
  it.waits(it.file, start);
  assert.equal(parks(it, start), true);
  assert.equal(parks(it, start + TURN_MS - 1), true);
  assert.equal(parks(it, start + TURN_MS), false, 'the turn is over');
  closeWindow({ file: it.file, writer: FIXER });
  it.waits(it.file, start + TURN_MS);
  assert.equal(parks(it, start + TURN_MS + 1), false, 'asking again renews nothing');
  it.mark(start + TURN_MS + 5000);
  assert.equal(parks(it, start + TURN_MS + 5001), false, 'nor does the next build that fails on the same bytes');
}));

test('a fix that does not cure the error lets the build run, and its failure gives one more turn', () => broken((it) => {
  const start = Date.now();
  it.mark(start);
  it.waits(it.file, start);
  assert.equal(parks(it, start), true);
  writeFileSync(it.file, 'still broken\n');
  assert.equal(parks(it, start + 1000), false, 'the edit landed: the build tries it');
  it.mark(start + 2000);
  assert.equal(parks(it, start + 2001), true, 'a new break');
  assert.equal(parks(it, start + 2001 + TURN_MS), false, 'with one turn of its own');
}));

test('a running build is waited for and not stopped; the turn is counted from its end', () => broken(async (it) => {
  const start = Date.now();
  const hold = join(it.dir, 'slots', `${SLOT_PREFIX}running`);
  writeFileSync(hold, JSON.stringify({ pid: process.pid, host: hostname(), label: 'running', jobs: 1, scope: it.scope, targetDir: '/t', ts: new Date(start).toISOString() }));
  it.mark(start);
  it.waits(it.file, start);
  assert.equal(parks(it, start), true);
  assert.equal(parks(it, start + 5 * TURN_MS), true, 'the turn has not begun while the file is being compiled');
  const held = await waitForBuild({ file: it.file, capS: 0, pollMs: 5, writer: FIXER, tickets: () => [], limits: () => ({ budget: 8 }), commitFree: () => Infinity });
  assert.equal(held.free, false, 'the edit does not go in under the running build');
  rmSync(hold);
  it.waits(it.file, start + 5 * TURN_MS);
  assert.equal(parks(it, start + 5 * TURN_MS), true);
  assert.equal(parks(it, start + 6 * TURN_MS), false);
}));

test('the fixer\'s own running build refuses it nothing, so its turn begins and ends all the same', () => broken((it) => {
  const start = Date.now();
  writeFileSync(join(it.dir, 'slots', `${SLOT_PREFIX}own`), JSON.stringify({ pid: process.pid, host: hostname(), label: 'own', jobs: 1, writer: FIXER, scope: it.scope, targetDir: '/t', ts: new Date(start).toISOString() }));
  it.mark(start);
  it.waits(it.file, start);
  assert.equal(parks(it, start), true);
  assert.equal(parks(it, start + TURN_MS), false);
}));

test('the writer\'s wait answers free at once instead of naming the earlier build that would start first', () => broken(async (it) => {
  const queued = { ...it.ticket, name: 'q', label: 'earlier build', jobs: 1, elastic: true, targetDir: '/t' };
  const wait = () => waitForBuild({ file: it.file, capS: 0, pollMs: 5, writer: FIXER, tickets: () => [queued], limits: () => ({ budget: 8 }), commitFree: () => Infinity });
  assert.equal((await wait()).free, false, 'control: the earlier build goes first');
  it.mark();
  assert.equal((await wait()).free, true);
}));
