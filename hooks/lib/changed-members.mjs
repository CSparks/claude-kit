// changed-members — whether landed commits changed a named member of a file (KIT-T1790).
//
//   changesMember(root, shas, path, members) -> true when, in any of the commits, `path` holds a changed line (added or removed)
//                                               that names one of `members`, or a hunk whose git function context (the text after
//                                               the second `@@`) names one, i.e. the hunk sits inside that member's body
//
// A member is a plain word (\w+), matched whole. A commit that creates or deletes the file changes every member of it. Any
// doubt (a failed patch read, a file with no hunk such as a binary) answers true: the file then counts as changed.

import { git } from './exec.mjs';

const HUNK_HEAD = /^@@[^@]*@@ ?(.*)$/;
const WHOLE_FILE = /^(?:new|deleted) file mode\b/m;

const wordIn = (text, member) => new RegExp(String.raw`(?<!\w)${member}(?!\w)`).test(text);

function hunkTexts(diff) {
  const texts = [];
  for (const l of diff.split('\n')) {
    const head = HUNK_HEAD.exec(l);
    if (head) texts.push(head[1]);
    else if (texts.length && (l.startsWith('+') || l.startsWith('-'))) texts.push(l.slice(1));
  }
  return texts;
}

function patchOf(root, sha, path) {
  const base = ['-C', root, 'diff-tree', '--no-renames', '--no-commit-id', '-r', '--root'];
  if (!git([...base, '--name-only', sha, '--', path]).trim()) return null;
  return git([...base, '-p', '-U0', sha, '--', path]);
}

export function changesMember(root, shas, path, members) {
  for (const sha of shas) {
    const diff = patchOf(root, sha, path);
    if (diff === null) continue;
    const texts = hunkTexts(diff);
    if (!texts.length || WHOLE_FILE.test(diff)) return true;
    if (texts.some((t) => [...members].some((m) => wordIn(t, m)))) return true;
  }
  return false;
}
