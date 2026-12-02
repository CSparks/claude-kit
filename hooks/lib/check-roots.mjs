// check-roots.mjs — the checkouts one writer's crate edits and cargo checks can sit in (KIT-T1722). A hook process stands in the
// repo the session started in, or in the submodule a `cd` moved it to, so one writer's records fall under different roots from
// call to call: its edits under the repo that holds the file, its checks under whichever root the hook ran in. The check watch
// writes under one root and reads every root that can hold a record, so a check never goes unseen because it was recorded
// beside the other root.
//
//   outermostRoot(root)   -> the superproject at the top of `root`'s chain, or `root` itself
//   submodulePaths(root)  -> absolute paths of the submodules `root` declares
//   checkTrees(root)      -> [root, outermost, ...their submodules], each once

import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { gitTry } from './exec.mjs';

const MAX_DEPTH = 4;
const sameDir = (a, b) => String(a).replace(/\\/g, '/').replace(/\/+$/, '').toLowerCase() === String(b).replace(/\\/g, '/').replace(/\/+$/, '').toLowerCase();

export function outermostRoot(root) {
  let top = root;
  for (let depth = 0; depth < MAX_DEPTH; depth += 1) {
    const up = gitTry(['rev-parse', '--show-superproject-working-tree'], top);
    const above = up.ok ? up.out.trim() : '';
    if (!above || sameDir(above, top)) break;
    top = above;
  }
  return top;
}

export function submodulePaths(root) {
  try {
    const file = join(root, '.gitmodules');
    return existsSync(file) ? [...readFileSync(file, 'utf8').matchAll(/^\s*path\s*=\s*(\S+)/gm)].map((m) => join(root, m[1])) : [];
  } catch {
    return [];
  }
}

export function checkTrees(root) {
  const top = outermostRoot(root);
  const all = [root, top, ...submodulePaths(top), ...submodulePaths(root)];
  return all.filter((tree, i) => all.findIndex((other) => sameDir(other, tree)) === i);
}
