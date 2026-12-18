// real-store.mjs — whether a hit of the store-shell scan names a store that exists: a path with an `.ai` folder name counts only when it
// stands in a repository that has adopted the workflow (KIT-T2109). A backup copy under D:/dev/framework-backups/…/.ai/tickets/ lies in
// no repository and is no store write. The source of a proven cp only READS the store: the scan judges the copy's destination as a
// hit of its own, so the source hit (`outsideTo`) never stands.
//
//   storeHitStands(found, command, { shell, cwd }) -> true when the hit is a write of a real store: the gate refuses it
//     a hit with ambiguous quoting, a path with no `.ai` folder name (a central data root) and a git call that cannot run all stand
//     (the check fails closed)

import { resolve } from 'node:path';
import { adopted, gitRootOfFileChecked, isStorePath } from './paths.mjs';
import { commandCwd } from './shell-cwd.mjs';
import { toPath } from './shell-segments.mjs';

export function storeHitStands(found, command, { shell = '', cwd = process.cwd() } = {}) {
  if (found.outsideTo) return false;
  if (found.ambiguous || !isStorePath(found.path)) return true;
  try {
    const dir = found.from || commandCwd(command, cwd, { upto: found.segment, shell });
    return adopted(gitRootOfFileChecked(resolve(dir, toPath(found.path))));
  } catch {
    return true;
  }
}
