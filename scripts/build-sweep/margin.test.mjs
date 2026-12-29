#!/usr/bin/env node
// margin.test.mjs — the sweep keeps a margin above the floor while builds keep coming (KIT-T2550).
// Run: node scripts/build-sweep/margin.test.mjs

import assert from 'node:assert/strict';
import { existsSync, mkdirSync, readdirSync, statSync, writeFileSync } from 'node:fs';
import { hostname } from 'node:os';
import { join } from 'node:path';
import { queueDir } from '../broker/build-slot-store.mjs';
import { limitState } from './drive-pass.mjs';
import { budgetHolds } from './guard.mjs';
import { DAY, QUIET, aged, buildFolder, listing, put, scratch, session, unit } from './fixture.mjs';
import { chooseItems } from './prune.mjs';
import { beforeBuild } from './shim-gate.mjs';
import { ENFORCE, GIB, storageConfigPath } from './storage-config.mjs';
import { sweep } from './sweep.mjs';

let passed = 0;
const ok = (name, cond) => { assert.ok(cond, name); passed += 1; };
const same = (name, actual, expected) => { assert.deepEqual(actual, expected, name); passed += 1; };
const HOUR = 60 * 60 * 1000;
const hash = (n) => n.toString(16).padStart(16, '0');
const code = (n) => `c${String(n).padStart(9, '0')}`;
const bytesIn = (dir) => listing(dir).reduce((sum, file) => sum + statSync(join(dir, file)).size, 0);
const config = (values) => ({ mode: ENFORCE, idleDays: 36500, capGb: 1e9, drives: {}, ...values });

// 1. a clearing starts under the start level, above the floor, and asks for the whole margin
{
  const drive = (free) => ({ id: 'E:', total: 466 * GIB, free: free * GIB });
  const cfg = config({ floorGb: 40, startGb: 70, targetGb: 100 });
  const need = (free) => limitState(drive(free), 0, cfg).need / GIB;
  same('above the start level nothing; under it, up to the target, floor still a long way off', [need(80), need(69), need(30)], [0, 31, 70]);
}

// 2. superseded sessions of a crate first, then the other compile cache, then what is linked, however old that is
{
  const now = Date.now();
  const item = (kind, name, days) => ({ kind, name, profile: 'p', bytes: 1, lastUse: now - days * DAY });
  const items = [item('unit', 'old-lib', 30), item('test', 'old-test', 20), item('incremental', 'game-aaaaaaaaaa', 9), item('incremental', 'game-bbbbbbbbbb', 1), item('incremental', 'other-cccccccccc', 12)];
  same('the order things go in', chooseItems(items, { need: 100, now }).map((it) => it.name), ['game-aaaaaaaaaa', 'other-cccccccccc', 'game-bbbbbbbbbb', 'old-lib', 'old-test']);
}

// 3. a folder a build holds: old compile cache goes between two compiles, nothing else does
{
  const s = scratch('sweep-between');
  put(s.at('app', 'Cargo.toml'), 1);
  const debug = buildFolder(s.at('app', 'target'));
  const busy = { ...QUIET, budgetHolds: () => [{ pid: 9, targetDir: s.at('app', 'target') }] };
  const old = join(debug, 'incremental', code(1).replace(/^/, 'game-'));
  const fill = () => {
    unit(debug, { pkg: 'serde', unit: 'lib-serde', hash: hash(1), ageDays: 30 });
    session(debug, `game-${code(1)}`, 3);
    session(debug, `game-${code(2)}`, 0);
  };
  const run = (system) => sweep({ roots: [s.root], cfg: config({ capGb: 1 / GIB, floorGb: 1 / GIB }), holds: [], system });
  const sessions = () => readdirSync(join(debug, 'incremental')).sort();
  fill();
  await run({ ...busy, lock: async () => null });
  same('while cargo holds its lock nothing goes', sessions(), [`game-${code(1)}`, `game-${code(2)}`]);
  await run({ ...busy, processes: () => null });
  same('with the process list unread nothing goes', sessions(), [`game-${code(1)}`, `game-${code(2)}`]);
  await run({ ...busy, lock: async () => { aged(join(old, 's-1-abc'), 0); return { release: async () => {} }; } });
  ok('a session written after it was chosen stays', existsSync(old));
  // Older than what the ledger recorded, so the session counts as unused since.
  aged(join(old, 's-1-abc'), 4);
  aged(old, 4);
  await run({ ...busy, lockHoldMs: -1 });
  ok('the lock goes back when its time is up', existsSync(old));
  let released = 0;
  await run({ ...busy, lock: async () => ({ release: async () => { released += 1; } }) });
  same('the old session goes under the lock; the one in use and the compiled unit stay', [sessions(), existsSync(join(debug, 'deps', `libserde-${hash(1)}.rlib`)), released], [[`game-${code(2)}`], true, 1]);
  s.remove();
}

// 3b. a build that waits in the queue holds no lock and runs no cargo: its folder is in use all the same
{
  const s = scratch('sweep-waiting');
  put(s.at('app', 'Cargo.toml'), 1);
  const debug = buildFolder(s.at('app', 'target'));
  const slots = s.at('slots');
  mkdirSync(queueDir(slots), { recursive: true });
  writeFileSync(join(queueDir(slots), 'ticket'), JSON.stringify({ host: hostname(), pid: process.pid, targetDir: s.at('app', 'target'), cwd: s.at('app') }));
  unit(debug, { pkg: 'serde', unit: 'lib-serde', hash: hash(1), ageDays: 30 });
  session(debug, `game-${code(1)}`, 30);
  session(debug, `game-${code(2)}`, 20);
  session(debug, `tool-${code(3)}`, 30);
  // The library, its test build and its check of one crate each keep a session of their own under one name.
  session(debug, `app-${code(4)}`, 8 / 24);
  session(debug, `app-${code(5)}`, 2 / 24);
  session(debug, `app-${code(6)}`, 1 / 24);
  const receipt = await sweep({ roots: [s.root], cfg: config({ capGb: 1 / GIB, floorGb: 1 / GIB }), holds: [], system: { ...QUIET, budgetHolds: () => budgetHolds(slots) } });
  same('only the session a newer one of its crate superseded goes: the compiled unit, the newest session of each crate and every session used today stay', [readdirSync(join(debug, 'incremental')).sort(), existsSync(join(debug, 'deps', `libserde-${hash(1)}.rlib`)), receipt.removed > 0], [[`app-${code(4)}`, `app-${code(5)}`, `app-${code(6)}`, `game-${code(2)}`, `tool-${code(3)}`], true, true]);
  s.remove();
}

// 4. a made-up drive fills while builds keep coming: the folder is held the whole time and free space never reaches the floor
{
  const s = scratch('sweep-filling');
  put(s.at('app', 'Cargo.toml'), 1);
  const debug = buildFolder(s.at('app', 'target'));
  const size = { drive: 30000, session: 1000, floor: 6000, start: 9000, target: 12000 };
  const free = () => size.drive - bytesIn(s.at('app'));
  const system = { ...QUIET, budgetHolds: () => [{ pid: 9, targetDir: s.at('app', 'target') }], driveOf: () => ({ id: 'M:', total: size.drive, free: free() }) };
  const cfg = config({ floorGb: size.floor / GIB, startGb: size.start / GIB, targetGb: size.target / GIB });
  unit(debug, { pkg: 'serde', unit: 'lib-serde', hash: hash(1), ageDays: 30, bytes: 2000 });
  let lowest = size.drive;
  let clearings = 0;
  const BUILDS = 60;
  for (let build = 1; build <= BUILDS; build += 1) {
    // Three hours pass between builds, so each build's session is older than the recent ones by the next.
    const later = build * 3 * HOUR;
    session(debug, `game-${code(build)}`, -later / DAY, size.session);
    lowest = Math.min(lowest, free());
    const receipt = await sweep({ roots: [s.root], cfg, holds: [], system, idle: false, trigger: 'after-build', now: Date.now() + later });
    if (receipt.removed) {
      clearings += 1;
      ok(`build ${build}: a clearing ends at the target`, free() >= size.target);
    }
  }
  ok('free space never reached the floor', lowest > size.floor);
  ok('it cleared again and again, not at every build', clearings >= 5 && clearings < BUILDS / 2);
  ok('the newest session and the compiled unit are still there', existsSync(join(debug, 'incremental', `game-${code(BUILDS)}`)) && existsSync(join(debug, 'deps', `libserde-${hash(1)}.rlib`)));
  s.remove();
}

// 5. a build started under the start level is let through at once, with a clearing beside it
{
  const s = scratch('sweep-early');
  writeFileSync(storageConfigPath(), JSON.stringify({ mode: ENFORCE, floorGb: 1e-6, startGb: 1e9, targetGb: 1e9 }));
  const started = [];
  const answer = await beforeBuild({ args: ['build'], cwd: s.root }, { start: (args) => started.push(args) });
  same('not refused, not held up, one clearing started', [answer, started], [null, [['--check']]]);
  s.remove();
}

console.log(`build-sweep margin: ${passed} passed, 0 failed`);
