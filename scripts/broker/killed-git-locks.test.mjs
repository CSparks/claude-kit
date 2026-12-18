// killed-git-locks.mjs (KIT-T2126): a git the broker's kill ends while it writes the index leaves `.git/index.lock`; the kill removes it
// when no git process is left and the lock is newer than the run, and leaves any other lock alone.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync, spawn } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, utimesSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { killTree } from './children.mjs';
import { releasedLine, releaseKilledGitLocks } from './killed-git-locks.mjs';
import { listProcesses } from './build-contention.mjs';
import { startRun, waitRun } from './detached-run.mjs';

const NO_GIT = () => [{ name: 'node.exe' }, { name: 'cmd.exe' }];
const A_GIT = () => [{ name: 'node.exe' }, { name: 'git.exe' }];
const LOCK_AGE_S = 3600;

function repo() {
  const root = mkdtempSync(join(tmpdir(), 'kgl-'));
  execFileSync('git', ['init', '-q'], { cwd: root });
  return root;
}
const lockOf = (root) => join(root, '.git', 'index.lock');
const withLock = (root, ageS = 0) => {
  writeFileSync(lockOf(root), '');
  const when = new Date(Date.now() - ageS * 1000);
  utimesSync(lockOf(root), when, when);
};

/** A repo whose `git add` hangs inside a clean filter while it holds the index lock. */
function slowAdd(root) {
  writeFileSync(join(root, '.gitattributes'), '*.slow filter=slow\n');
  writeFileSync(join(root, 'x.slow'), 'hello\n');
  const sleeper = join(root, 'sleep.cjs').replace(/\\/g, '/');
  writeFileSync(sleeper, 'setTimeout(() => {}, 60000); process.stdin.resume();\n');
  execFileSync('git', ['config', 'filter.slow.clean', `node ${sleeper}`], { cwd: root });
  return `git add x.slow`;
}
const gitRuns = () => listProcesses().some((row) => /^git(?:-[\w-]+)?(?:\.exe)?$/i.test(row.name));
const until = async (what, ready) => { for (let i = 0; i < 100 && !ready(); i++) await new Promise((r) => setTimeout(r, 100)); assert.ok(ready(), what); };

test('a lock written since the run began is removed when no git process is left', () => {
  const root = repo();
  withLock(root);
  const removed = releaseKilledGitLocks({ cwd: root, sinceMs: Date.now() - 10_000, list: NO_GIT });
  assert.equal(removed.length, 1);
  assert.match(removed[0].replace(/\\/g, '/'), /\/kgl-[^/]+\/\.git\/index\.lock$/);
  assert.equal(existsSync(lockOf(root)), false);
});

test('a lock stays while any git process runs', () => {
  const root = repo();
  withLock(root);
  assert.deepEqual(releaseKilledGitLocks({ cwd: root, sinceMs: Date.now() - 10_000, list: A_GIT }), []);
  assert.equal(existsSync(lockOf(root)), true);
});

test('a lock stays when the process list could not be read', () => {
  const root = repo();
  withLock(root);
  assert.deepEqual(releaseKilledGitLocks({ cwd: root, sinceMs: Date.now() - 10_000, list: () => [] }), []);
  assert.equal(existsSync(lockOf(root)), true);
});

test('a lock older than the run is not the run\'s and stays', () => {
  const root = repo();
  withLock(root, LOCK_AGE_S);
  assert.deepEqual(releaseKilledGitLocks({ cwd: root, sinceMs: Date.now() - 10_000, list: NO_GIT }), []);
  assert.equal(existsSync(lockOf(root)), true);
});

test('no lock, and a folder that is no repository, remove nothing', () => {
  assert.deepEqual(releaseKilledGitLocks({ cwd: repo(), sinceMs: 0, list: NO_GIT }), []);
  assert.deepEqual(releaseKilledGitLocks({ cwd: mkdtempSync(join(tmpdir(), 'kgl-none-')), sinceMs: 0, list: NO_GIT }), []);
});

test('the output line names the lock removed, and is empty for none', () => {
  assert.match(releasedLine(['D:/r/.git/index.lock']), /removed D:\/r\/\.git\/index\.lock, left by a git the kill ended/);
  assert.equal(releasedLine([]), '');
});

test('the hard kill of a git that is writing the index leaves its lock, and the release removes it', async () => {
  const root = repo();
  slowAdd(root);
  const started = Date.now() - 1000;
  const child = spawn('git', ['add', 'x.slow'], { cwd: root, stdio: 'ignore', windowsHide: true });
  await until('git add took the index lock', () => existsSync(lockOf(root)));
  killTree(child.pid);
  await new Promise((r) => setTimeout(r, 500));
  assert.equal(existsSync(lockOf(root)), true, 'the killed git left its lock (the fault)');
  assert.equal(releaseKilledGitLocks({ cwd: root, sinceMs: started, list: NO_GIT }).length, 1);
  assert.equal(existsSync(lockOf(root)), false);
});

test('a builds run killed at its limit while its git holds the index lock leaves no lock', async (t) => {
  if (gitRuns()) return t.skip('another git runs on this machine: the worker keeps the lock it cannot prove stale');
  const root = repo();
  mkdirSync(join(root, '.ai'));
  const record = startRun({ command: slowAdd(root), cwd: root, root, limitS: 2 });
  const ended = waitRun(root, record.id, { capS: 40 });
  assert.equal(ended.status, 'timeout');
  const output = readFileSync(ended.out, 'utf8');
  if (existsSync(lockOf(root)) && gitRuns()) return t.skip('another git started while the run was killed: the worker rightly kept the lock');
  assert.equal(existsSync(lockOf(root)), false, `the lock stayed; output: ${output}`);
  assert.match(output, /removed .*index\.lock/);
});
