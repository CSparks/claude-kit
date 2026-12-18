// target-owner.mjs — a cargo build writes only into a target folder of its own source tree (KIT-T2107).
// Cargo keys a local crate by its workspace-relative path, so a scratch export of a game built into the live checkout's target
// folder overwrites the live tree's artifacts and fingerprints, and the next live build links stale rlibs.
//
//   sourceRootOf(path)                      -> the nearest folder at or above `path` holding a Cargo.lock, a .git or a workspace
//                                              Cargo.toml, as its real path; '' when none does
//   foreignTarget(targetDir, cwd)           -> null, or { targetRoot, cwdRoot } when `targetDir` lies in a source tree other than
//                                              the one `cwd` is in; null when either has no source root (a folder outside every tree), and
//                                              when one root is a private export under `<checkout>/.git/` of the checkout holding the other
//                                              (the pre-push gate's export of the pushed commit, KIT-T2112)
//   foreignTargetText({ targetDir, targetRoot, cwdRoot }) -> the refusal the build shim prints

import { existsSync, readFileSync, realpathSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';

const WORKSPACE_TABLE = /^\s*\[workspace\]/m;
const GIT_FOLDER = '/.git/';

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

const comparable = (path) => {
  const slashed = path.replace(/\\/g, '/').replace(/\/+$/, '');
  return process.platform === 'win32' ? slashed.toLowerCase() : slashed;
};

// A root under `<checkout>/.git/` is a private export of that checkout's own commit (the pre-push gate's): it belongs to the
// checkout when the other root lies inside the checkout's work tree.
function exportOf(root, other) {
  const at = comparable(root).indexOf(GIT_FOLDER);
  if (at < 0) return false;
  const checkout = comparable(root).slice(0, at);
  return comparable(other).startsWith(`${checkout}/`);
}

export function foreignTarget(targetDir, cwd) {
  if (!targetDir) return null;
  const targetRoot = sourceRootOf(targetDir);
  const cwdRoot = sourceRootOf(cwd);
  if (!targetRoot || !cwdRoot) return null;
  const same = comparable(targetRoot) === comparable(cwdRoot) || exportOf(cwdRoot, targetRoot) || exportOf(targetRoot, cwdRoot);
  return same ? null : { targetRoot, cwdRoot };
}

export const foreignTargetText = ({ targetDir, targetRoot, cwdRoot }) => [
  `[build-budget] refused: the target folder ${targetDir} belongs to another source tree (${targetRoot}), not the one this build runs in (${cwdRoot}).`,
  'Cargo keys a local crate by its workspace-relative path, so this build would overwrite that tree\'s artifacts and the next build there would link stale ones.',
  'Give this build its own target folder: one beneath its own tree, or one outside every source tree (a baseline build of an export uses its own).',
].join('\n');
