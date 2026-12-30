// publish-programs.mjs — the Rust programs a published copy holds in its bin/ (KIT-T2283): the hook service and, beside it,
// the worker it starts to sync the store, the program of the Codex hook lines (hooks/codex), the build runner (broker/build-run.mjs),
// the search command (bin/q), the other commands (bin/t) and the status line of Claude Code.
//
//   requiredPrograms(tree)                 -> the program files `tree`/bin has to hold; none when the tree has no Rust workspace
//   missingPrograms(tree)                  -> those of them it does not hold
//   buildPrograms(tree, { targetDir })     -> builds them in release from `tree` and puts them in `tree`/bin; throws on a failed build

import { copyFileSync, existsSync, mkdirSync } from 'node:fs';
import { join } from 'node:path';
import { spawnSync } from 'node:child_process';
import { CHILD_OPTIONS } from './runtime-publish-guard.mjs';

/** The programs by the Cargo package that builds them. */
const PROGRAMS = { 'hook-service': ['hook-service', 'kit-hook'], 'kit-sync-data': ['kit-sync-data'], 'kit-build': ['kit-build'], 'kit-q': ['kit-q'], 'kit-api': ['kit'], 'kit-status-line': ['kit-status-line'] };
const PROGRAM_PACKAGES = Object.keys(PROGRAMS);
const EXE = process.platform === 'win32' ? '.exe' : '';

const workspace = (tree) => join(tree, 'rust', 'Cargo.toml');

export const requiredPrograms = (tree) => (existsSync(workspace(tree)) ? Object.values(PROGRAMS).flat().map((name) => `${name}${EXE}`) : []);

export const missingPrograms = (tree) => requiredPrograms(tree).filter((file) => !existsSync(join(tree, 'bin', file)));

export function buildPrograms(tree, { targetDir }) {
  if (!requiredPrograms(tree).length) return;
  const built = spawnSync('cargo', ['build', '--release', '--manifest-path', workspace(tree), ...PROGRAM_PACKAGES.flatMap((name) => ['-p', name])], {
    env: { ...process.env, CARGO_TARGET_DIR: targetDir }, stdio: ['ignore', 'inherit', 'inherit'], ...CHILD_OPTIONS,
  });
  if (built.status !== 0) throw new Error(`the release build of ${PROGRAM_PACKAGES.join(' and ')} failed (${built.error?.message ?? `cargo ended with ${built.status}`})`);
  mkdirSync(join(tree, 'bin'), { recursive: true });
  for (const file of requiredPrograms(tree)) {
    const from = join(targetDir, 'release', file);
    if (existsSync(from)) copyFileSync(from, join(tree, 'bin', file));
  }
}
