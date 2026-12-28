// target-owner.test.mjs — a build whose CARGO_TARGET_DIR (or --target-dir) lies inside another source tree is refused (KIT-T2107).
// Cargo keys a local crate by its workspace-relative path, so a scratch export of the game building into the live checkout's target
// folder overwrote that tree's artifacts and the next live build failed against stale rlibs.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { chmodSync, mkdirSync, mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { delimiter, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { foreignTarget, foreignTargetText, sourceRootOf } from './target-owner.mjs';

const RUNNER = fileURLToPath(new URL('./build-run.mjs', import.meta.url));
const REFUSED_EXIT = 64;

function tree(parent, name) {
  const root = join(parent, name);
  mkdirSync(join(root, 'crates', 'a'), { recursive: true });
  writeFileSync(join(root, 'Cargo.lock'), '');
  writeFileSync(join(root, 'Cargo.toml'), '[workspace]\nmembers = ["crates/a"]\n');
  writeFileSync(join(root, 'crates', 'a', 'Cargo.toml'), '[package]\nname = "a"\n');
  return root;
}
const base = mkdtempSync(join(tmpdir(), 'tgt-owner-'));
const live = tree(base, 'live');
const scratch = tree(base, 'scratch');
const outside = join(base, 'baseline-target');
mkdirSync(outside);

test('the source root of a path is the nearest folder holding a Cargo.lock, a .git or a workspace manifest', () => {
  assert.equal(sourceRootOf(join(live, 'target')), sourceRootOf(join(live, 'crates', 'a')));
  assert.notEqual(sourceRootOf(join(live, 'target')), sourceRootOf(join(scratch, 'target')));
  assert.equal(sourceRootOf(outside), '');
});

test('KIT-T2107: a target folder in another source tree is foreign to a build in this one', () => {
  const found = foreignTarget(join(live, 'target'), scratch);
  assert.ok(found, 'the live tree\'s target folder is foreign to the scratch export');
  assert.match(foreignTargetText({ targetDir: join(live, 'target'), ...found }), /another source tree/);
  assert.match(foreignTargetText({ targetDir: join(live, 'target'), ...found }), /its own target folder/);
});

test('a target folder in the build\'s own tree, in a member of it, or outside every source tree is not foreign', () => {
  assert.equal(foreignTarget(join(live, 'target'), live), null);
  assert.equal(foreignTarget(join(live, 'target'), join(live, 'crates', 'a')), null);
  assert.equal(foreignTarget(outside, scratch), null);
  assert.equal(foreignTarget('', scratch), null);
  assert.equal(foreignTarget(join(live, 'target'), outside), null, 'a build outside every source tree has nothing to compare');
});

// KIT-T2112: the pre-push gate builds a private export of the pushed commit under the checkout's own .git, into the checkout's target.
function checkoutWithGateExport(parent, name) {
  const root = join(parent, name);
  const workspace = tree(root, 'rust');
  mkdirSync(join(root, '.git'), { recursive: true });
  const exported = tree(join(root, '.git', 'rg-gate-export'), 'rust');
  return { root, workspace, exported };
}
const game = checkoutWithGateExport(base, 'game');
const other = checkoutWithGateExport(base, 'other');

test('KIT-T2112: an export of the checkout under its own .git builds into the checkout\'s target folder', () => {
  assert.equal(foreignTarget(join(game.workspace, 'target'), game.exported), null);
  assert.equal(foreignTarget(join(game.workspace, 'target'), join(game.exported, 'crates', 'a')), null);
  assert.equal(foreignTarget(join(game.exported, 'target'), game.workspace), null, 'and the other way round');
});

test('KIT-T2112: an export under another checkout\'s .git, or beside it, stays foreign to this checkout\'s target', () => {
  assert.ok(foreignTarget(join(game.workspace, 'target'), other.exported), 'a gate export of a different checkout');
  assert.ok(foreignTarget(join(game.workspace, 'target'), other.workspace));
  assert.ok(foreignTarget(join(game.workspace, 'target'), scratch));
  assert.ok(foreignTarget(join(other.workspace, 'target'), game.exported));
});

test('KIT-T2112: the build shim lets the gate export build into its own checkout\'s target and still refuses another\'s', () => {
  const own = shim(['test', '-p', 'a'], game.exported, { CARGO_TARGET_DIR: join(game.workspace, 'target') });
  assert.equal(own.status, 0, own.stderr);
  const foreign = shim(['test', '-p', 'a'], other.exported, { CARGO_TARGET_DIR: join(game.workspace, 'target') });
  assert.equal(foreign.status, REFUSED_EXIT, foreign.stderr);
});

function fakeCargo(dir) {
  const probe = join(dir, 'probe.mjs');
  writeFileSync(probe, "console.log('cargo ran');");
  const win = process.platform === 'win32';
  const file = join(dir, win ? 'cargo.cmd' : 'cargo');
  writeFileSync(file, win ? `@"${process.execPath}" "${probe}" %*\r\n` : `#!/bin/sh\nexec "${process.execPath}" "${probe}" "$@"\n`);
  if (!win) chmodSync(file, 0o755);
}

function shim(args, cwd, extraEnv) {
  const dir = mkdtempSync(join(base, 'bin-'));
  fakeCargo(dir);
  const env = {
    ...process.env, PATH: `${dir}${delimiter}${process.env.PATH}`, CLAUDE_KIT_BUG_STORE: join(dir, 'no-kit-store'),
    CLAUDE_KIT_BUILD_SLOT_DIR: join(dir, 'slots'), CLAUDE_KIT_BUILD_BUDGET_FILE: join(dir, 'budget.json'), CLAUDE_KIT_REAP_STAMP_DIR: join(dir, 'state'),
    CLAUDE_KIT_PHYSICAL_CORES: '16', CLAUDE_KIT_GAME_RUNNING: '0', CLAUDE_KIT_BUILD_MAX_WAIT_S: '5', CLAUDE_KIT_COMMIT_FREE_BYTES: String(2 ** 40), ...extraEnv,
  };
  delete env.CLAUDE_KIT_BUILD_HELD;
  delete env.CARGO_TARGET_DIR;
  Object.assign(env, extraEnv);
  return spawnSync(process.execPath, [RUNNER, 'cargo', ...args], { env, cwd, encoding: 'utf8' });
}

test('KIT-T2107: the build shim refuses a build into another tree\'s target folder and starts no cargo', () => {
  const viaEnv = shim(['build'], scratch, { CARGO_TARGET_DIR: join(live, 'target') });
  assert.equal(viaEnv.status, REFUSED_EXIT, viaEnv.stderr);
  assert.match(viaEnv.stderr, /another source tree/);
  assert.doesNotMatch(viaEnv.stdout, /cargo ran/);
  const viaFlag = shim(['build', '--target-dir', join(live, 'target')], scratch, {});
  assert.equal(viaFlag.status, REFUSED_EXIT, viaFlag.stderr);
  const test = shim(['test', '-p', 'a'], scratch, { CARGO_TARGET_DIR: join(live, 'target') });
  assert.equal(test.status, REFUSED_EXIT);
});

test('KIT-T2302: from the checkout root a --manifest-path build is judged by the workspace it names, so its lane folder builds', () => {
  const root = join(base, 'repo');
  mkdirSync(join(root, '.git'), { recursive: true });
  const workspace = tree(root, 'rust');
  const manifest = join('rust', 'Cargo.toml');
  const own = shim(['check', '--manifest-path', manifest, '--target-dir', join(workspace, 'target', 'lane-a')], root, {});
  assert.equal(own.status, 0, own.stderr);
  assert.match(own.stdout, /cargo ran/);
  const other = shim(['check', '--manifest-path', join(scratch, 'Cargo.toml'), '--target-dir', join(workspace, 'target')], workspace, {});
  assert.equal(other.status, REFUSED_EXIT, 'a manifest of another tree does not build into this one\'s folder');
});

test('KIT-T2107: its own target folder, a baseline folder outside every tree, and no setting all build', () => {
  for (const [cwd, env] of [[live, { CARGO_TARGET_DIR: join(live, 'target') }], [scratch, { CARGO_TARGET_DIR: outside }], [scratch, {}]]) {
    const r = shim(['build'], cwd, env);
    assert.equal(r.status, 0, r.stderr);
    assert.match(r.stdout, /cargo ran/);
  }
});
