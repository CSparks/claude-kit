// bootstrap-dry-run.test.mjs — `bootstrap.mjs --dry-run` and DRY_RUN=1 change nothing on disk, and an unknown argument
// is refused before anything is written (KIT-T1968). Every run is against a temp home.
// Run: node scripts/bootstrap-dry-run.test.mjs

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, readdirSync, readlinkSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, join, relative } from 'node:path';
import { tmpdir } from 'node:os';
import { fileURLToPath } from 'node:url';

const BOOTSTRAP = join(dirname(fileURLToPath(import.meta.url)), '..', 'bootstrap.mjs');

function write(root, path, text) {
  mkdirSync(dirname(join(root, path)), { recursive: true });
  writeFileSync(join(root, path), text);
}

function installedHome() {
  const home = mkdtempSync(join(tmpdir(), 'kit-bootstrap-dry-'));
  const runtime = '.claude/claude-kit-runtime/current';
  write(home, `${runtime}/scripts/q.mjs`, '');
  write(home, `${runtime}/user-config/CLAUDE.global.md`, 'new base\n');
  write(home, `${runtime}/user-config/statusline.sh`, 'new statusline\n');
  write(home, `${runtime}/commands/one.md`, 'command\n');
  write(home, '.claude/CLAUDE.md', 'live contract\n');
  write(home, '.claude/statusline.sh', 'live statusline\n');
  write(home, '.claude/private/CLAUDE.md', 'overlay\n');
  write(home, '.claude/private/commands/mine.md', 'private command\n');
  write(home, '.claude/installed/marker.txt', 'installed plugin\n');
  write(home, '.claude/plugins/installed_plugins.json', JSON.stringify({
    plugins: { 'claude-kit@claude-kit': [{ installPath: join(home, '.claude', 'installed') }] },
  }));
  return home;
}

function snapshot(root) {
  const out = {};
  const walk = (dir) => {
    for (const e of readdirSync(dir, { withFileTypes: true })) {
      const path = join(dir, e.name);
      const key = relative(root, path);
      if (e.isSymbolicLink()) out[key] = `link -> ${readlinkSync(path)}`;
      else if (e.isDirectory()) { out[key] = 'dir'; walk(path); }
      else out[key] = readFileSync(path, 'utf8');
    }
  };
  walk(root);
  return out;
}

function bootstrap(home, args = [], extra = {}) {
  const claude = join(home, '.claude');
  return spawnSync(process.execPath, [BOOTSTRAP, ...args], {
    cwd: home,
    encoding: 'utf8',
    env: {
      ...process.env,
      HOME: home, USERPROFILE: home, CLAUDE_HOME: claude,
      CLAUDE_KIT_RUNTIME: join(claude, 'claude-kit-runtime'),
      CLAUDE_KIT_PRIVATE: join(claude, 'private'),
      CLAUDE_KIT_REGISTRY: join(claude, 'no-registry.json'),
      CLAUDE_DATA: '', DRY_RUN: '', LINK_TOOLING: '',
      ...extra,
    },
  });
}

function assertUntouched(home, args, extra) {
  const before = snapshot(home);
  const run = bootstrap(home, args, extra);
  assert.deepEqual(snapshot(home), before);
  return run;
}

function withHome(make, body) {
  const home = make();
  try { body(home); } finally { rmSync(home, { recursive: true, force: true, maxRetries: 5 }); }
}

test('--dry-run leaves an installed home byte for byte as it was', () => withHome(installedHome, (home) => {
  const run = assertUntouched(home, ['--dry-run']);
  assert.equal(run.status, 0, run.stderr);
  assert.match(run.stdout, /\[dry-run\] compose/);
  assert.match(run.stdout, /\[dry-run\] plugin install/);
}));

test('DRY_RUN=1 leaves an installed home byte for byte as it was', () => withHome(installedHome, (home) => {
  assert.equal(assertUntouched(home, [], { DRY_RUN: '1' }).status, 0);
}));

test('--dry-run with LINK_TOOLING=1 creates no tooling folders or links', () => withHome(installedHome, (home) => {
  assert.equal(assertUntouched(home, ['--dry-run'], { LINK_TOOLING: '1' }).status, 0);
}));

test('--dry-run on a machine with no ~/.claude creates none', () => withHome(() => mkdtempSync(join(tmpdir(), 'kit-bootstrap-bare-')), (home) => {
  assert.equal(assertUntouched(home, ['--dry-run']).status, 0);
}));

test('a misspelled flag is refused and nothing is written', () => withHome(installedHome, (home) => {
  const run = assertUntouched(home, ['--dryrun']);
  assert.notEqual(run.status, 0);
  assert.match(run.stderr, /unknown argument --dryrun/);
}));

test('control: with no flag the same home is installed into', () => withHome(installedHome, (home) => {
  const run = bootstrap(home);
  assert.equal(run.status, 0, run.stderr);
  assert.match(readFileSync(join(home, '.claude', 'CLAUDE.md'), 'utf8'), /new base/);
}));
