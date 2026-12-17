// run-window.mjs (KIT-T2012): `builds --run` hands the command the end of its wait window, so a runner stops starting units
// that cannot finish inside it.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { startRun, waitRun } from './detached-run.mjs';
import { WINDOW_END_ENV, unitFits, windowEnv, windowLeftS } from './run-window.mjs';
import { BUILDS_HELP } from '../../hooks/lib/builds-run-usage.mjs';

const STARTED = '2026-12-17T10:00:00.000Z';
const STARTED_S = Date.parse(STARTED) / 1000;
const at = (secondsAfterStart) => () => (STARTED_S + secondsAfterStart) * 1000;

function printingRun(options) {
  const root = mkdtempSync(join(tmpdir(), 'rw-'));
  execFileSync('git', ['init', '-q'], { cwd: root });
  mkdirSync(join(root, '.ai'));
  const file = join(root, 'env.mjs');
  writeFileSync(file, `console.log('END=' + process.env.${WINDOW_END_ENV});`);
  const record = startRun({ command: `node "${file.replace(/\\/g, '/')}"`, cwd: root, root, ...options });
  const ended = waitRun(root, record.id, { capS: 30 });
  return { record, ended, printed: readFileSync(ended.out, 'utf8') };
}

test('the window end is the start plus the wait window, in whole epoch seconds', () => {
  assert.deepEqual(windowEnv(STARTED, 170), { [WINDOW_END_ENV]: String(STARTED_S + 170) });
});

test('a run with no wait window names no end', () => {
  assert.deepEqual(windowEnv(STARTED, 0), {});
  assert.deepEqual(windowEnv(STARTED, undefined), {});
});

test('the seconds left count down from the end and never go negative', () => {
  const env = windowEnv(STARTED, 170);
  assert.equal(windowLeftS(env, at(0)), 170);
  assert.equal(windowLeftS(env, at(150)), 20);
  assert.equal(windowLeftS(env, at(400)), 0);
});

test('no window named means no limit: the seconds left are null and every unit fits', () => {
  assert.equal(windowLeftS({}, at(0)), null);
  assert.equal(unitFits(10000, {}, at(0)), true);
  assert.equal(windowLeftS({ [WINDOW_END_ENV]: 'soon' }, at(0)), null);
});

test('a unit fits only when its expected seconds are at most the seconds left', () => {
  const env = windowEnv(STARTED, 170);
  assert.equal(unitFits(70, env, at(100)), true);
  assert.equal(unitFits(71, env, at(100)), false);
  assert.equal(unitFits(1, env, at(400)), false);
});

test('the run hands its command the window end, and its record keeps the window', () => {
  const { record, printed } = printingRun({ windowS: 170 });
  assert.equal(record.windowS, 170);
  assert.equal(Number(/END=(\d+)/.exec(printed)?.[1]), Math.floor(Date.parse(record.startedAt) / 1000) + 170);
});

test('a run started with no window names none to its command', () => {
  const { ended, printed } = printingRun({});
  assert.equal(ended.windowS, undefined);
  assert.match(printed, /END=undefined/);
});

test('builds --help tells a runner author the variable and what to do with it', () => {
  const help = BUILDS_HELP.join('\n');
  assert.match(help, new RegExp(WINDOW_END_ENV));
  assert.match(help, /stop starting/i);
});
