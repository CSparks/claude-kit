// A shell segment that runs the kit's restore-tree verb (KIT-T1340): the verb that puts directories back to a revision and
// removes the files that revision lacks, so git's history, not the call, is the author of every byte it writes.
//
//   restoreTreeCall(text) -> boolean
//     True for the bare command `restore-tree` (or `restore-tree.mjs`); a program or script of that name at a path is never
//     the verb. Leading assignments are skipped.

import { basename } from 'node:path';
import { shellArgs } from '../../lib/shell-segments.mjs';

const VERB = /^restore-tree(?:\.mjs)?$/i;
const ENV_ASSIGN = /^[A-Za-z_][A-Za-z0-9_]*=/;
const PATH_SEPARATOR = /[\\/]/;
const nameOf = (word) => basename(word).replace(/\.(?:exe|cmd|bat)$/i, '');

export function restoreTreeCall(text) {
  const words = shellArgs(text);
  while (words.length && ENV_ASSIGN.test(words[0])) words.shift();
  return words.length > 0 && VERB.test(nameOf(words[0])) && !PATH_SEPARATOR.test(words[0]);
}
