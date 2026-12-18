// script-alias.mjs — whether a path word names the same file, or a folder holding it, as a script, through links (KIT-T2130).
//
//   scriptIdentity(script, cwd) -> { real, inode }   the script's real path (every link in it and its folders followed, a missing
//                                                     tail kept) and its device:inode when the file exists (a hard link shares it)
//   realPath(path, cwd) -> string                    the real path of any word, resolved from `cwd`
//   sameRealPath(a, b) -> boolean                    two real paths compared the way the platform compares names
//   aliasOf(word, identity, cwd) -> boolean          the word is the script, a folder above it, or a hard link of it

import { existsSync, realpathSync, statSync } from 'node:fs';
import { basename, dirname, resolve, sep } from 'node:path';
import { toPath } from './shell-segments.mjs';

const CASE_BLIND = process.platform === 'win32';
const folded = (path) => (CASE_BLIND ? path.toLowerCase() : path);

export const sameRealPath = (a, b) => folded(a) === folded(b);

export function realPath(path, cwd) {
  const absolute = resolve(cwd || process.cwd(), toPath(path));
  const tail = [];
  let probe = absolute;
  while (!existsSync(probe)) {
    const up = dirname(probe);
    if (up === probe) return absolute;
    tail.unshift(basename(probe));
    probe = up;
  }
  try { return resolve(realpathSync.native(probe), ...tail); } catch { return absolute; }
}

function inodeOf(path) {
  try {
    const stat = statSync(path);
    return stat.isFile() && stat.ino ? `${stat.dev}:${stat.ino}` : '';
  } catch { return ''; }
}

export const scriptIdentity = (script, cwd) => {
  const real = realPath(script, cwd);
  return { real, inode: inodeOf(real) };
};

export function aliasOf(word, identity, cwd) {
  const real = realPath(word, cwd);
  const folder = real.endsWith(sep) ? real : `${real}${sep}`;
  return sameRealPath(real, identity.real) || folded(identity.real).startsWith(folded(folder)) || (identity.inode !== '' && inodeOf(real) === identity.inode);
}
