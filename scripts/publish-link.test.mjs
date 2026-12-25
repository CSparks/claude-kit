#!/usr/bin/env node
// The link `current` of a published kit (KIT-T2283): whoever reads through it while a publish or a step back moves it finds a
// copy every time, and one that was lost is there again after the next publish. Everything lives in a temporary folder.
// Starts one reader thread and at most 40 short programs, one after the other.
// Needs `cargo build -p hook-service` (debug or release) under CARGO_TARGET_DIR; that part is named as not run without.
// Run: node scripts/publish-link.test.mjs

import { copyFileSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { Worker } from 'node:worker_threads';

import { ROOT, cleanup, reporter, tmpDir } from '../hooks/test-harness.mjs';
import { CLIENT, pointCurrent } from './publish-link.mjs';

const { ok, done } = reporter('publish-link');
const TARGET = process.env.CARGO_TARGET_DIR || join(ROOT, 'rust', 'target');
const [BUILT] = ['release', 'debug'].map((profile) => join(TARGET, profile, CLIENT)).filter((file) => existsSync(file))
  .sort((a, b) => statSync(b).mtimeMs - statSync(a).mtimeMs);
const MOVES = 30;
const COPIES = ['aaa1111', 'bbb2222'];

/** Reads the file until told to stop, and answers how often it was there and how often not. */
const READER = `
const { parentPort, workerData } = require('node:worker_threads');
const { readFileSync } = require('node:fs');
const seen = { found: 0, missed: 0 };
const flag = new Int32Array(workerData.flag);
parentPort.postMessage('reads');
while (!Atomics.load(flag, 0)) {
  try { readFileSync(workerData.file); seen.found += 1; } catch { seen.missed += 1; }
}
parentPort.postMessage(seen);
`;

const next = (worker) => new Promise((settle, fail) => { worker.once('message', settle); worker.once('error', fail); });

function runtime(withProgram) {
  const root = tmpDir('kit-link-');
  for (const sha of COPIES) {
    mkdirSync(join(root, sha, 'bin'), { recursive: true });
    writeFileSync(join(root, sha, 'name'), sha);
    if (withProgram) copyFileSync(BUILT, join(root, sha, 'bin', CLIENT));
  }
  return root;
}
const name = (root) => { try { return readFileSync(join(root, 'current', 'name'), 'utf8'); } catch { return ''; } };

async function moved() {
  const root = runtime(true);
  pointCurrent(root, COPIES[0]);
  const flag = new SharedArrayBuffer(Int32Array.BYTES_PER_ELEMENT);
  const reader = new Worker(READER, { eval: true, workerData: { file: join(root, 'current', 'name'), flag } });
  await next(reader);
  try {
    for (let turn = 1; turn <= MOVES; turn += 1) pointCurrent(root, COPIES[turn % COPIES.length]);
  } finally {
    Atomics.store(new Int32Array(flag), 0, 1);
  }
  const { found, missed } = await next(reader);
  ok(`a copy is there at every one of ${found + missed} reads while the link moves ${MOVES} times (missed ${missed})`, found > MOVES && missed === 0);
  ok('it leads to the copy named last, and nothing is left beside it', name(root) === COPIES[MOVES % COPIES.length] && readdirSync(root).length === COPIES.length + 1);
  rmSync(join(root, 'current'), { recursive: true });
  pointCurrent(root, COPIES[1]);
  ok('a link that was lost is made again', name(root) === COPIES[1]);
}

function withoutProgram() {
  const root = runtime(false);
  for (const sha of [COPIES[0], COPIES[1], COPIES[0]]) {
    pointCurrent(root, sha);
    ok(`between copies from before the program the link still moves to ${sha}`, name(root) === sha && readdirSync(root).length === COPIES.length + 1);
  }
  let said = '';
  try { pointCurrent(root, 'ccc3333'); } catch (error) { said = error.message; }
  ok('a copy that is not there is refused and the link stays', said.includes('ccc3333') && name(root) === COPIES[0]);
}

try {
  if (BUILT) await moved();
  else console.log('  not run: no built kit-hook');
  withoutProgram();
} finally {
  cleanup();
}
done();
