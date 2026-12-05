// push-gate-run.test.mjs — a `git push` that `builds --run` runs never holds the remote connection open across the repo's
// pre-push gate (KIT-T1766): the gate runs first, the push then finds the hook's stamp and passes at once.
// The fixture hook stamps its exact stdin line and arguments, and logs `full` when it did the work, `fast` when the stamp matched.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { startRun, waitRun } from './detached-run.mjs';

const WAIT_S = 90;
const HOOK = [
  '#!/bin/sh',
  'dir="$(git rev-parse --git-dir)"',
  'input="$(cat)"',
  'if [ -f "$dir/gate-stamp" ] && [ "$(cat "$dir/gate-stamp")" = "$input $*" ]; then echo fast >> "$dir/gate-log"; exit 0; fi',
  'echo full >> "$dir/gate-log"',
  '[ -f "$dir/gate-refuse" ] && { echo "pre-push: refused" >&2; exit 1; }',
  'printf "%s" "$input $*" > "$dir/gate-stamp"',
  'exit 0',
  '',
].join('\n');

const git = (cwd, ...args) => execFileSync('git', args, { cwd, encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] }).trim();
const slash = (p) => p.replace(/\\/g, '/');

// A run root holding `app/`, a work repo whose origin is a bare repo, one commit pushed, one commit ahead, the gate hook installed.
function fixture({ trackingRef = true } = {}) {
  const root = mkdtempSync(join(tmpdir(), 'pg-'));
  execFileSync('git', ['init', '-q'], { cwd: root });
  mkdirSync(join(root, '.ai'));
  const bare = join(root, 'origin.git');
  const app = join(root, 'app');
  execFileSync('git', ['init', '-q', '--bare', '-b', 'main', bare]);
  mkdirSync(app);
  git(app, 'init', '-q', '-b', 'main');
  git(app, 'config', 'user.email', 't@example.com');
  git(app, 'config', 'user.name', 't');
  git(app, 'remote', 'add', 'origin', slash(bare));
  writeFileSync(join(app, 'a.txt'), 'a');
  git(app, 'add', 'a.txt');
  git(app, 'commit', '-q', '-m', 'a');
  git(app, 'push', '-q', 'origin', 'main');
  if (!trackingRef) git(app, 'update-ref', '-d', 'refs/remotes/origin/main');
  writeFileSync(join(app, 'b.txt'), 'b');
  git(app, 'add', 'b.txt');
  git(app, 'commit', '-q', '-m', 'b');
  const hook = join(app, '.git', 'hooks', 'pre-push');
  writeFileSync(hook, HOOK);
  chmodSync(hook, 0o755);
  const log = () => { const f = join(app, '.git', 'gate-log'); return existsSync(f) ? readFileSync(f, 'utf8').split('\n').filter(Boolean) : []; };
  return { root, bare, app, log, remoteMain: () => git(bare, 'rev-parse', 'main') };
}

function run(f, command) {
  const record = startRun({ command, cwd: f.root, root: f.root });
  return waitRun(f.root, record.id, { capS: WAIT_S });
}

test('a pushed branch runs the gate before git push, so the push itself takes the stamp: hook full then fast, remote at HEAD', () => {
  const f = fixture();
  const ended = run(f, 'cd app && git push origin main 2>&1');
  assert.equal(ended.exit, 0, readFileSync(ended.out, 'utf8'));
  assert.deepEqual(f.log(), ['full', 'fast']);
  assert.equal(f.remoteMain(), git(f.app, 'rev-parse', 'HEAD'));
});

test('the remote already holds the branch and no tracking ref exists: the gate sees the remote tip the push will send', () => {
  const f = fixture({ trackingRef: false });
  const ended = run(f, 'cd app && git push origin main 2>&1');
  assert.equal(ended.exit, 0, readFileSync(ended.out, 'utf8'));
  assert.deepEqual(f.log(), ['full', 'fast']);
  assert.equal(f.remoteMain(), git(f.app, 'rev-parse', 'HEAD'));
});

test('a gate that refuses ends the run non-zero before any push: one hook call, the remote unchanged', () => {
  const f = fixture();
  const before = f.remoteMain();
  writeFileSync(join(f.app, '.git', 'gate-refuse'), '');
  const ended = run(f, 'cd app && git push origin main 2>&1');
  assert.notEqual(ended.exit, 0);
  assert.deepEqual(f.log(), ['full']);
  assert.equal(f.remoteMain(), before);
});

test('a push with --no-verify is left alone: the hook never runs and the push lands', () => {
  const f = fixture();
  const ended = run(f, 'cd app && git push --no-verify origin main 2>&1');
  assert.equal(ended.exit, 0, readFileSync(ended.out, 'utf8'));
  assert.deepEqual(f.log(), []);
  assert.equal(f.remoteMain(), git(f.app, 'rev-parse', 'HEAD'));
});

test('a command that is not a push never runs the hook', () => {
  const f = fixture();
  const ended = run(f, 'cd app && git status --short && git log -1 --format=%s');
  assert.equal(ended.exit, 0);
  assert.deepEqual(f.log(), []);
});
