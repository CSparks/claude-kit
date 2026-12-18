// checkout.mjs — where land-patch may run (KIT-T2069): the git root of the working folder, adopted by the kit, not under an
// excluded tree, on branch main, with no unmerged path left by an earlier apply.
//
//   landingCheckout(cwd) -> { root, key } | { problem }
//     root  the checkout's real path, for file work
//     key   the root as git prints it, the key the write gates keep their ledgers under

import { existsSync } from 'node:fs';
import { join } from 'node:path';
import { excludedRoot } from '../../hooks/lib/excluded-trees.mjs';
import { gitTry } from '../../hooks/lib/exec.mjs';
import { gitRoot } from '../../hooks/lib/paths.mjs';
import { realOrNull } from '../move-lines/guard.mjs';

const MAIN = 'main';

export function unmergedPaths(root) {
  const listing = gitTry(['diff', '--name-only', '--diff-filter=U', '-z'], root);
  return listing.ok ? listing.out.split('\0').filter(Boolean) : [`(git diff failed: ${listing.out.trim()})`];
}

export function landingCheckout(cwd) {
  const key = gitRoot(cwd);
  if (!key) return { problem: `${cwd} is not inside a git checkout` };
  const root = realOrNull(key);
  if (!root || !existsSync(join(root, '.ai'))) return { problem: `${key} is not a checkout the kit has adopted (no .ai folder)` };
  if (excludedRoot(root)) return { problem: `${key} is under an excluded tree: the kit is off there` };
  const branch = gitTry(['symbolic-ref', '--short', '-q', 'HEAD'], root);
  if (!branch.ok || branch.out.trim() !== MAIN) return { problem: `${key} is on ${branch.ok ? branch.out.trim() : 'no branch (detached HEAD)'}, not ${MAIN}: land-patch lands onto main only` };
  const unmerged = unmergedPaths(root);
  if (unmerged.length) return { problem: `${key} already holds unmerged paths (${unmerged.slice(0, 3).join(', ')}${unmerged.length > 3 ? ', ...' : ''}): resolve them first` };
  return { root, key };
}
