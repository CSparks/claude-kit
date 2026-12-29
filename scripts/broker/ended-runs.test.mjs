#!/usr/bin/env node
// ended-runs.test.mjs — `builds --ended [N]` lists the last ended runs (KIT-T2542).
// Run: node scripts/broker/ended-runs.test.mjs

import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { after, test } from 'node:test';
import { fileURLToPath } from 'node:url';

const STATUS_CLI = fileURLToPath(new URL('./build-status.mjs', import.meta.url));
const dirs = [];
after(() => dirs.forEach((d) => rmSync(d, { recursive: true, force: true })));

function checkout() {
  const root = mkdtempSync(join(tmpdir(), 'kit-ended-'));
  dirs.push(root);
  mkdirSync(join(root, 'target', 'broker', 'runs'), { recursive: true });
  spawnSync('git', ['init', '-q'], { cwd: root });
  return root;
}

function record(root, id, seconds, command) {
  const startedAt = '2026-12-29T07:00:00.000Z';
  const endedAt = new Date(Date.parse(startedAt) + seconds * 1000).toISOString();
  writeFileSync(join(root, 'target', 'broker', 'runs', `${id}.json`), JSON.stringify({ id, command, startedAt, endedAt }));
}

const log = (root, ...rows) => writeFileSync(join(root, 'target', 'broker', 'finished.log'), rows.map((r, i) => `2026-12-29T07:0${i}:00.000Z ${r} ticket=-\n`).join(''));
const ended = (root, ...args) => spawnSync(process.execPath, [STATUS_CLI, '--ended', ...args], { cwd: root, encoding: 'utf8' });

test('the last N ended runs: id, exit, time taken, agent and the command cut short, oldest first', () => {
  const root = checkout();
  record(root, 'run-a', 3, 'cargo test -p one');
  record(root, 'run-b', 42, `cargo test -p two --test ${'long_name_'.repeat(20)}\necho second-line`);
  log(root, 'run-a exit0 agent=aaa', 'j-7 passed agent=zz', 'run-b exit101 agent=bbb', 'run-gone timeout agent=-');
  const two = ended(root, '2');
  assert.equal(two.status, 0, two.stderr);
  const [b, gone, ...more] = two.stdout.trimEnd().split('\n');
  assert.deepEqual(more, []);
  assert.match(b, /^run-b {2}exit101 {2}42 s {2}bbb {2}cargo test -p two --test long_name_.*\.\.\.$/);
  assert.ok(b.length < 130, `cut short: ${b.length}`);
  assert.equal(gone, 'run-gone  timeout  - s  -  -');
  assert.match(ended(root).stdout, /^run-a {2}exit0 {2}3 s {2}aaa {2}cargo test -p one\n/);
});

test('no runs says so, and a count that is no number is a usage error', () => {
  const root = checkout();
  const none = ended(root);
  assert.equal(none.status, 0);
  assert.match(none.stdout, /no ended runs/);
  assert.equal(ended(root, 'ten').status, 64);
});
