// commit-staged-patch — the route for committing a writer's own hunks of a file that also holds another writer's
// unstaged lines (KIT-T1912): a commit by path takes the whole file, so the writer stages the hunks with
// `git apply --cached <patch>` and commits bare with `[staged-patch: <patch>]` in the message. The claim checks pass
// only while the index holds exactly the changes of that patch.
//
//   STAGED_PATCH_ROUTE -> the lines a claim refusal prints about this route
//   stagedPatchVerdict({ root, cited, command, shell, cwd, mode }) -> null (no marker) | { ok: true } | { ok: false, why }

import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { git } from '../../lib/exec.mjs';
import { firstGitCall } from '../../lib/git-calls.mjs';

export const STAGED_PATCH_ROUTE = [
  'A file of yours that also holds another writer\'s unstaged lines: a commit by path would take their lines too.',
  'Stage your hunks only (`git apply --cached <patch>`), then in a later call commit bare with [staged-patch: <patch>]',
  'in the message; it passes while the index holds exactly that patch.',
];

const MARKER = /\[staged-patch:\s*([^\]\n]+?)\s*\]/i;
const INDEX_WRITERS = ['add', 'stage', 'rm', 'mv', 'apply', 'reset', 'restore', 'update-index', 'read-tree', 'stash', 'checkout'];
const FILE_HEAD = /^diff --git "?a\/.*?"? "?b\/(.*?)"?$/;
const WHOLE_FILE_CHANGE = /^(?:new file mode|deleted file mode|old mode|new mode) /;
const BINARY = /^(?:Binary files |GIT binary patch)/;
const MAX_SHOWN = 10;

/** file -> the changed lines of a unified diff, in order; context and hunk positions are left out. */
function changesOf(diff) {
  const files = new Map();
  let changes = null;
  let inHunk = false;
  for (const raw of diff.split('\n')) {
    const line = raw.replace(/\r$/, '');
    const head = FILE_HEAD.exec(line);
    if (head) {
      changes = files.get(head[1]) || [];
      files.set(head[1], changes);
      inHunk = false;
    } else if (!changes) continue;
    else if (line.startsWith('@@')) inHunk = true;
    else if (BINARY.test(line)) changes.push(null);
    else if (inHunk ? /^[+-]/.test(line) : WHOLE_FILE_CHANGE.test(line)) changes.push(line);
  }
  return files;
}

const same = (a, b) => !!a && !!b && a.length === b.length && a.every((line, i) => line !== null && line === b[i]);

export function stagedPatchVerdict({ root, cited, command, shell, cwd, mode }) {
  const marker = MARKER.exec(cited);
  if (!marker) return null;
  const refuse = (why) => ({ ok: false, why });
  if (mode !== 'staged') return refuse('the commit must be bare: a path, -a or an unread call takes more than the staged hunks');
  if (firstGitCall(command, INDEX_WRITERS, { shell, cwd })) return refuse('the same command changes the index after this check: stage in an earlier call');
  let patch;
  try {
    patch = changesOf(readFileSync(resolve(cwd, marker[1]), 'utf8'));
  } catch {
    return refuse(`the patch ${marker[1]} cannot be read`);
  }
  const staged = changesOf(git(['diff', '--cached', '--no-color', '--no-ext-diff', '--no-renames', '--src-prefix=a/', '--dst-prefix=b/'], root));
  const differing = [...new Set([...staged.keys(), ...patch.keys()])].filter((file) => !same(staged.get(file), patch.get(file)));
  if (!staged.size) return refuse('nothing is staged');
  return differing.length ? refuse(`the index differs from the patch in: ${differing.slice(0, MAX_SHOWN).join(', ')}`) : { ok: true };
}
