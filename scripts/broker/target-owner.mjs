// target-owner.mjs — a cargo build writes only into a target folder of its own source tree (KIT-T2107).
// Cargo keys a local crate by its workspace-relative path, so a scratch export of a game built into the live checkout's target
// folder overwrites the live tree's artifacts and fingerprints, and the next live build links stale rlibs.
//
//   sourceRootOf(path)                      -> the nearest folder at or above `path` holding a Cargo.lock, a .git or a workspace
//                                              Cargo.toml, as its real path; '' when none does
//   foreignTarget(targetDir, cwd)           -> null, or { targetRoot, cwdRoot } when `targetDir` lies in a source tree other than
//                                              the one `cwd` is in; null when either has no source root (a folder outside every tree)
//   foreignTargetText({ targetDir, targetRoot, cwdRoot }) -> the refusal the build shim prints

import { existsSync, readFileSync, realpathSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';

const WORKSPACE_TABLE = /^\s*\[workspace\]/m;

const holdsWorkspace = (dir) => {
  try { return WORKSPACE_TABLE.test(readFileSync(join(dir, 'Cargo.toml'), 'utf8')); } catch { return false; }
};
const marksRoot = (dir) => existsSync(join(dir, 'Cargo.lock')) || existsSync(join(dir, '.git')) || holdsWorkspace(dir);

export function sourceRootOf(path) {
  for (let dir = resolve(path); ; dir = dirname(dir)) {
    if (marksRoot(dir)) return realpathSync(dir);
    if (dirname(dir) === dir) return '';
  }
}

export function foreignTarget(targetDir, cwd) {
  if (!targetDir) return null;
  const targetRoot = sourceRootOf(targetDir);
  const cwdRoot = sourceRootOf(cwd);
  if (!targetRoot || !cwdRoot) return null;
  const same = process.platform === 'win32' ? targetRoot.toLowerCase() === cwdRoot.toLowerCase() : targetRoot === cwdRoot;
  return same ? null : { targetRoot, cwdRoot };
}

export const foreignTargetText = ({ targetDir, targetRoot, cwdRoot }) => [
  `[build-budget] refused: the target folder ${targetDir} belongs to another source tree (${targetRoot}), not the one this build runs in (${cwdRoot}).`,
  'Cargo keys a local crate by its workspace-relative path, so this build would overwrite that tree\'s artifacts and the next build there would link stale ones.',
  'Give this build its own target folder: one beneath its own tree, or one outside every source tree (a baseline build of an export uses its own).',
].join('\n');
