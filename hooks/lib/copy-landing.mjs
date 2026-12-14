// Can this cp or mv write a hand-authored source file of the repo? (inert-command, KIT-T1938)
//
//   copiesNoSource(text, { root, cwd }) -> true when `text` is a cp or mv in the proven shape of shell-copy-target.mjs (plain
//     literal operands, options that cannot move the destination) and none of its landings (the destination, the name a source takes
//     inside a destination directory, anything beneath a recursive or glob landing) is a source path, as written or once resolved
//
// Resolution: a landing is judged by where it really lands, symlinks and junctions followed down its nearest existing
// ancestor (lands-outside-repo.mjs realPath); a landing that is itself a symlink or junction, or that resolves to a source
// path inside `root`, is a source write. A landing that resolves outside `root` touches no file of the repo.

import { lstatSync } from 'node:fs';
import { isAbsolute, relative, resolve } from 'node:path';
import { copyTargets } from './shell-copy-target.mjs';
import { isSourcePath } from './shell-source-write.mjs';
import { realPath } from './lands-outside-repo.mjs';
import { slashed } from './source-path.mjs';
import { toPath } from './shell-segments.mjs';

const COPY_CALL = /^\s*(cp|mv)\s+([\s\S]*)$/i;
const OUTSIDE = /^\.\.(?:[\\/]|$)/;

const isLink = (path) => {
  try { return lstatSync(path).isSymbolicLink(); } catch { return false; }
};

function landsOnSource(path, { root, cwd }) {
  if (isSourcePath(path)) return true;
  const absolute = resolve(cwd, toPath(path));
  if (isLink(absolute)) return true;
  const inside = relative(realPath(root), realPath(absolute));
  return !OUTSIDE.test(inside) && !isAbsolute(inside) && isSourcePath(slashed(inside));
}

export function copiesNoSource(text, { root, cwd }) {
  const call = COPY_CALL.exec(text);
  const { proven } = root && call ? copyTargets(call[1], call[2]) : {};
  if (!proven) return false;
  return [...proven.landings, ...proven.under, proven.destination, proven.directory].filter(Boolean)
    .every((path) => !landsOnSource(path, { root, cwd }));
}
