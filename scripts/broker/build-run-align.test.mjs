// build-run-align.test.mjs — the cargo shim aligns source mtimes with the target folder's last build (KIT-T2134).
// Cargo frees a crate by mtime alone; a tracked file whose content changed but whose mtime stayed older than the last build made
// `builds --run cargo test` measure old code. The shim path (builds --run, an agent shell) now touches such a file before cargo starts.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { chmodSync, mkdirSync, statSync, utimesSync, writeFileSync } from 'node:fs';
import { delimiter, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { g } from './patchkit.mjs';
import { cleanup, makeRepo, tempDir } from './testkit.mjs';

const RUNNER = fileURLToPath(new URL('./build-run.mjs', import.meta.url));
const OLD_S = 1_700_000_000;
const PLENTY_OF_MEMORY = 2 ** 40;
const mtimeS = (path) => statSync(path).mtimeMs / 1000;

function fakeCargo(dir) {
  const probe = join(dir, 'probe.mjs');
  writeFileSync(probe, 'console.log("built");');
  const win = process.platform === 'win32';
  const file = join(dir, win ? 'cargo.cmd' : 'cargo');
  writeFileSync(file, win ? `@"${process.execPath}" "${probe}" %*\r\n` : `#!/bin/sh\nexec "${process.execPath}" "${probe}" "$@"\n`);
  if (!win) chmodSync(file, 0o755);
}

function shimBuild(repo, bin, target) {
  const env = { ...process.env, PATH: `${bin}${delimiter}${process.env.PATH}`, CARGO_TARGET_DIR: target, CLAUDE_KIT_BUILD_MAX_WAIT_S: '20', CLAUDE_KIT_GAME_RUNNING: '0', CLAUDE_KIT_COMMIT_FREE_BYTES: String(PLENTY_OF_MEMORY), CLAUDE_KIT_BUG_STORE: join(bin, 'no-kit-store'), CLAUDE_KIT_BUILD_SLOT_DIR: join(bin, 'slots'), CLAUDE_KIT_REAP_STAMP_DIR: join(bin, 'state') };
  delete env.CLAUDE_KIT_BUILD_HELD;
  const r = spawnSync(process.execPath, [RUNNER, 'cargo', 'test', '-p', 'x'], { env, cwd: repo, encoding: 'utf8' });
  assert.equal(r.status, 0, r.stderr);
}

test('KIT-T2134: a build through the cargo shim touches a dirty source file whose content changed but whose mtime stayed old', () => {
  const repo = makeRepo(tempDir('align-repo-'));
  const bin = tempDir('align-bin-');
  const target = tempDir('align-target-');
  try {
    fakeCargo(bin);
    mkdirSync(join(repo, 'src'));
    const file = join(repo, 'src', 'streets.rs');
    writeFileSync(file, 'pub fn streets() -> u32 { 0 }\n');
    g(['add', '-A'], repo);
    g(['commit', '-qm', 'streets'], repo);
    writeFileSync(file, 'pub fn streets() -> u32 { 1 }\n');
    utimesSync(file, OLD_S, OLD_S);
    shimBuild(repo, bin, target);
    assert.equal(mtimeS(file), OLD_S, 'the first build has no earlier record: nothing to compare with');
    writeFileSync(file, 'pub fn streets() -> u32 { 464 }\n');
    utimesSync(file, OLD_S, OLD_S);
    shimBuild(repo, bin, target);
    assert.ok(mtimeS(file) > OLD_S, 'the changed content got a fresh mtime, so cargo rebuilds the crate');
    shimBuild(repo, bin, target);
    const settled = mtimeS(file);
    shimBuild(repo, bin, target);
    assert.equal(mtimeS(file), settled, 'a file whose content did not change since the last build keeps its mtime');
  } finally { cleanup(repo); cleanup(bin); cleanup(target); }
});
