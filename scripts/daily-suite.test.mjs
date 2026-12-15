// daily-suite.test.mjs — the once-a-day full-suite run waits for a quiet machine, runs the project's own
// full-suite npm script through the broker's suite runner and files one regression on red (KIT-T1963).
// Run: node scripts/daily-suite.test.mjs

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { dailySuite } from './daily-suite.mjs';

const RED_WHILE_BAD = 'node -e "process.exit(require(\'fs\').existsSync(\'bad.txt\') ? 1 : 0)"';
const MINUTE_MS = 60_000;

function project(scripts = { 'check:all': RED_WHILE_BAD }) {
  const root = mkdtempSync(join(tmpdir(), 'kit-daily-suite-'));
  const home = mkdtempSync(join(tmpdir(), 'kit-daily-home-'));
  process.env.CLAUDE_KIT_SWEEP_HOME = home;
  const git = (...args) => execFileSync('git', args, { cwd: root, encoding: 'utf8' });
  const commit = (file, text) => {
    writeFileSync(join(root, file), text);
    git('add', '--', file);
    git('-c', 'user.email=t@t', '-c', 'user.name=t', '-c', 'core.hooksPath=.', 'commit', '-qm', `add ${file}`);
  };
  git('init', '-q', '-b', 'main');
  commit('.gitignore', 'target/\n');
  commit('package.json', JSON.stringify({ scripts }));
  const bugs = [];
  let time = Date.now();
  const run = (over = {}) => dailySuite({
    root, fileBug: (b) => (bugs.push(b), true), othersBuilding: () => false,
    clock: () => time, sleep: (ms) => { time += ms; }, pollMs: 100, ...over,
  });
  const remote = mkdtempSync(join(tmpdir(), 'kit-daily-origin-'));
  const publishThenRewind = () => {
    execFileSync('git', ['init', '-q', '--bare', '-b', 'main', remote]);
    git('remote', 'add', 'origin', remote);
    git('push', '-q', 'origin', 'main');
    git('reset', '-q', '--hard', 'HEAD~1');
  };
  const done = () => {
    delete process.env.CLAUDE_KIT_SWEEP_HOME;
    for (const d of [root, home, remote]) rmSync(d, { recursive: true, force: true, maxRetries: 5 });
  };
  return { root, home, bugs, commit, run, done, publishThenRewind };
}

test('a quiet machine runs check:all with no approval: green files nothing, red files one regression', () => {
  const p = project();
  try {
    assert.equal(p.run().status, 'passed');
    assert.deepEqual(p.bugs, []);
    assert.equal(p.run().status, 'unchanged', 'the same HEAD is not run twice');
    p.commit('bad.txt', 'x');
    assert.equal(p.run().status, 'failed');
    assert.equal(p.bugs.length, 1);
    assert.equal(p.bugs[0].type, 'regression');
    assert.equal(p.bugs[0].cwd, p.root);
    p.commit('other.txt', 'x');
    assert.equal(p.run().status, 'failed');
    assert.equal(p.bugs.length, 1, 'the same failing set is filed once');
    assert.match(readFileSync(join(p.home, 'daily-suite.log'), 'utf8'), /failed/);
  } finally { p.done(); }
});

test('check:daily is preferred over check:all when the project has it', () => {
  const p = project({ 'check:all': 'node -e "process.exit(1)"', 'check:daily': 'node -e "0"' });
  try {
    assert.equal(p.run().status, 'passed');
    assert.deepEqual(p.bugs, []);
  } finally { p.done(); }
});

test('uncommitted work in the checkout neither blocks the run nor reaches it', () => {
  const p = project();
  try {
    p.commit('lib.rs', 'ok');
    writeFileSync(join(p.root, 'lib.rs'), 'half-written');
    writeFileSync(join(p.root, 'bad.txt'), 'uncommitted');
    assert.equal(p.run().status, 'passed');
    assert.equal(readFileSync(join(p.root, 'lib.rs'), 'utf8'), 'half-written');
    assert.equal(readFileSync(join(p.root, 'bad.txt'), 'utf8'), 'uncommitted');
  } finally { p.done(); }
});

test('the run tests origin main even when the checkout lags behind it', () => {
  const p = project();
  try {
    p.commit('bad.txt', 'x');
    p.publishThenRewind();
    assert.equal(p.run().status, 'failed');
    assert.equal(p.bugs.length, 1);
  } finally { p.done(); }
});

test('a project without a full-suite script runs nothing and files nothing', () => {
  const p = project({ test: 'node -e "process.exit(1)"' });
  try {
    assert.equal(p.run().status, 'no-script');
    assert.deepEqual(p.bugs, []);
  } finally { p.done(); }
});

test('a machine that stays busy gets no run and no ticket', () => {
  const p = project();
  try {
    assert.equal(p.run({ othersBuilding: () => true }).status, 'not-quiet');
    assert.deepEqual(p.bugs, []);
  } finally { p.done(); }
});

test('the run starts once another build ends', () => {
  const p = project();
  try {
    let samples = 0;
    assert.equal(p.run({ othersBuilding: () => ++samples <= 2 }).status, 'passed');
    assert.ok(samples > 2);
  } finally { p.done(); }
});

test('a build that starts during the run cancels it; it files nothing', () => {
  const p = project({ 'check:all': 'node -e "setTimeout(() => {}, 60000)"' });
  try {
    let samples = 0;
    let time = Date.now();
    const clock = () => (time += MINUTE_MS);
    assert.equal(p.run({ othersBuilding: () => ++samples > 1, clock, sleep: (ms) => { time += ms; } }).status, 'not-quiet');
    assert.ok(samples > 1, 'the machine was sampled while the suite ran');
    assert.deepEqual(p.bugs, []);
  } finally { p.done(); }
});
