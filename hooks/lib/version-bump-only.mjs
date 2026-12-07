// version-bump-only — whether the landed commits changed a file by nothing but the value of a version constant (KIT-T1770).
//
//   versionBumpOnly(root, shas, path) -> true when every line the commits changed in `path` is one `const NAME = <integer>`
//                                        pair, NAME holding GENERATION, VERSION, REVISION or SCHEMA, with a new value and at
//                                        least one such pair; a new file, a deleted file, a binary file and any other edit -> false
//
// A cache-generation bump invalidates stored entries and alters no code path, so it is no work on a bug that names the file.
// Any doubt (a failed patch read, an unparsable line) answers false: the file then counts as changed. NAME ends in one of the
// four words as its last `_` segment, so GENERATION_RADIUS or VERSIONS_KEPT stays a real change.

import { git } from './exec.mjs';

const VERSION_NAME = /(?:^|_)(?:GENERATION|VERSION|REVISION|SCHEMA)$/;
const CONSTANT = /^\s*(?:[\w()]+\s+)*?(?:const|static|constexpr|final)\s+(?:[\w:<>]+\s+)*?([A-Z][A-Z0-9_]*)\s*(?::\s*[\w<>]+)?\s*=\s*(\d+)\s*;?\s*$/;

function hunkLines(diff) {
  const lines = diff.split('\n');
  const start = lines.findIndex((l) => l.startsWith('@@'));
  if (start < 0) return null;
  const body = lines.slice(start).filter((l) => l && !l.startsWith('@@') && !l.startsWith('\\'));
  return { removed: body.filter((l) => l.startsWith('-')).map((l) => l.slice(1)), added: body.filter((l) => l.startsWith('+')).map((l) => l.slice(1)) };
}

function bumpedPairs({ removed, added }) {
  if (!removed.length || removed.length !== added.length) return false;
  return removed.every((old, i) => {
    const before = CONSTANT.exec(old);
    const after = CONSTANT.exec(added[i]);
    return before && after && before[1] === after[1] && VERSION_NAME.test(before[1]) && before[2] !== after[2];
  });
}

export function versionBumpOnly(root, shas, path) {
  let touched = false;
  for (const sha of shas) {
    const names = git(['-C', root, 'diff-tree', '--name-only', '--no-renames', '--no-commit-id', '-r', '--root', sha, '--', path]);
    if (!names.trim()) continue;
    const lines = hunkLines(git(['-C', root, 'diff-tree', '-p', '-U0', '--no-renames', '--no-commit-id', '-r', '--root', sha, '--', path]));
    if (!lines || !bumpedPairs(lines)) return false;
    touched = true;
  }
  return touched;
}
