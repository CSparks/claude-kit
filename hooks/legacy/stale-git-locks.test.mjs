// stale-git-locks (KIT-T1977): a lock file a dead git left in .git is named at orient, only when no live git process is
// old enough to hold it, and is never removed. Run: node hooks/stale-git-locks.test.mjs

import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, utimesSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { adopted, cleanup, hook, reporter, tmpDir } from '../test-harness.mjs';
import { parsePosixProcesses, parseWindowsProcesses, staleLockLines } from './lib/git-locks.mjs';

const { ok, done } = reporter('stale-git-locks');
const MINUTE_MS = 60_000;
const DAY_MS = 24 * 60 * MINUTE_MS;
const NOW = Date.parse('2026-12-15T12:00:00Z');
const OLD_DAYS = 11;

function repo() {
  const dir = tmpDir('stale-git-locks-');
  execFileSync('git', ['init', '-q', '-b', 'main', dir]);
  return dir;
}

function lock(root, path, ageMs) {
  const file = join(root, '.git', path);
  mkdirSync(dirname(file), { recursive: true });
  writeFileSync(file, '');
  const at = new Date(NOW - ageMs);
  utimesSync(file, at, at);
  return file;
}

const none = () => [];
const startedAt = (ms) => () => [{ startedMs: ms, cmd: 'git add -A' }];
const read = (root, processes) => staleLockLines(root, { now: NOW, processes }).join('\n');

try {
  const clean = repo();
  ok('a repo with no lock files says nothing', read(clean, none) === '');

  const dead = repo();
  const index = lock(dead, 'index.lock', OLD_DAYS * DAY_MS);
  const said = read(dead, none);
  ok('an old index.lock with no git process is named with its path and age', said.includes('STALE GIT LOCK') && said.includes(index) && said.includes(`${OLD_DAYS} days`));
  ok('detection removes nothing', existsSync(index));
  ok('a git process that started before the lock may hold it: silent', read(dead, startedAt(NOW - (OLD_DAYS + 1) * DAY_MS)) === '');
  ok('a git process that started long after the lock cannot hold it: named', read(dead, startedAt(NOW - MINUTE_MS)).includes(index));
  ok('the fsmonitor daemon holds no lock, however old it is', read(dead, () => [{ startedMs: 0, cmd: 'git fsmonitor--daemon run' }]).includes(index));
  ok('when the process list cannot be read nothing is called stale', read(dead, () => null) === '');

  const fresh = repo();
  lock(fresh, 'index.lock', MINUTE_MS);
  let asked = 0;
  ok('a lock minutes old is left to its git', read(fresh, () => { asked += 1; return []; }) === '');
  ok('the process list is not read until an old lock exists', asked === 0);

  const many = repo();
  const stash = lock(many, 'index.stash.4242.lock', OLD_DAYS * DAY_MS);
  const ref = lock(many, join('refs', 'heads', 'main.lock'), OLD_DAYS * DAY_MS);
  const sub = lock(many, join('modules', 'framework', 'index.lock'), OLD_DAYS * DAY_MS);
  writeFileSync(join(many, '.git', 'modules', 'framework', 'HEAD'), 'ref: refs/heads/main\n');
  const all = read(many, none);
  ok('stash index locks, ref locks and a submodule index lock are found', all.includes(stash) && all.includes(ref) && all.includes(sub));

  ok('a folder that is no git repo says nothing', read(tmpDir('stale-git-locks-bare-'), none) === '');

  const win = parseWindowsProcesses(`1765800000000\tgit add -A\r\n1765800001000\t"C:\\Program Files\\Git\\git.exe" status\r\n`);
  ok('the Windows listing parses start time and command line', win.length === 2 && win[0].startedMs === 1765800000000 && win[0].cmd === 'git add -A');
  const posix = parsePosixProcesses('   01:30 git add -A\n2-03:04:05 /usr/bin/git fetch\n   00:10 vim notes.lock\n', NOW);
  ok('the POSIX listing keeps only git and turns elapsed time into a start time', posix.length === 2 && posix[0].startedMs === NOW - 90_000 && posix[1].startedMs === NOW - ((2 * 24 + 3) * 3600 + 4 * 60 + 5) * 1000);

  const project = adopted(false);
  if (!existsSync(join(project, '.git'))) execFileSync('git', ['init', '-q', '-b', 'main', project]);
  const ancient = join(project, '.git', 'index.stash.1.lock');
  writeFileSync(ancient, '');
  const y2k = new Date('2000-01-01T00:00:00Z');
  utimesSync(ancient, y2k, y2k);
  const orient = hook('orient.mjs', {}, project);
  ok('orient prints the stale lock', orient.out.includes('STALE GIT LOCK') && orient.out.includes('index.stash.1.lock'));
  ok('orient leaves the lock file in place', existsSync(ancient));
} finally {
  cleanup();
}
done();
