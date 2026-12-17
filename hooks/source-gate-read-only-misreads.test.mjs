#!/usr/bin/env node
// source-gate-read-only-misreads.test.mjs — read-only shell the source gates refused (KIT-T2033), one group per misread, each
// with controls that must still be refused: a form passes only when the gate proves it read-only.
// Run: node hooks/source-gate-read-only-misreads.test.mjs

import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { shellSourceWrites } from './lib/shell-source-write.mjs';
import { adopted, cleanup, git, hook, identify, reporter } from './test-harness.mjs';

const { ok, done } = reporter('source-gate-read-only-misreads');
const hits = (command) => shellSourceWrites(command, { shell: 'bash' });
const passes = (name, command) => ok(`passes: ${name}`, hits(command).length === 0);
const refuses = (name, command) => ok(`still refused: ${name}`, hits(command).length > 0);
const TAB = String.raw`$'\t'`;
const CASE_OPENER = 'case "$x" in a) :;; esac';

try {
  // 1. A $'\t' separator beside a process substitution that only reads.
  passes('sort -t with a tab over a process substitution', `sort -t${TAB} -k2 <(git ls-files) | head`);
  passes('join -t with a tab over two process substitutions', `join -t ${TAB} <(git ls-files) <(git ls-files) 2>&1 | head`);
  passes('tr to a tab fed from a process substitution', `tr '\\n' ${TAB} < <(git ls-files)`);
  passes('a read loop with a tab IFS fed from git stash list', `while IFS=${TAB} read -r a b; do echo "$a"; done < <(git stash list)`);
  refuses('a tab separator over a process substitution that cleans', `sort -t${TAB} <(git clean -fd)`);
  refuses('a tab separator over a process substitution that stashes', `sort -t${TAB} <(git stash)`);
  refuses('a tab separator over a process substitution that drops a stash entry with a path', `sort -t${TAB} <(git stash push -- hooks/a.mjs)`);
  refuses('a tab separator whose output is redirected', `sort -t${TAB} -k2 <(git ls-files) > hooks/a.mjs`);
  refuses('a tab separator beside a hard reset', `sort -t${TAB} <(git ls-files); git reset --hard`);

  // 2. A case statement around a read-only git call.
  passes('a case statement over a read loop of git stash list', 'while read -r l; do case "$l" in stash*) echo STASH;; *) echo "$l";; esac; done < <(git stash list)');
  passes('a case branch that lists the stash', 'case "$1" in stash) git stash list;; reset) echo no;; esac');
  refuses('a case branch that stashes', 'case "$x" in a) git stash;; esac');
  refuses('a case branch that cleans', 'case "$x" in a) git clean -fd;; esac');
  refuses('a case branch that resets hard', 'case "$x" in a) git reset --hard;; esac');
  refuses('a case branch that checks out a path', 'case "$x" in a) git checkout -- hooks/a.mjs;; esac');

  // 3. A printed label that holds the words of a git discard.
  passes('an echo label with git stash in a case branch', 'case $x in a) echo "git stash is risky";; esac');
  passes('an echo label with git clean in a case branch', 'case $x in a) echo "git clean";; esac');
  passes('a STASH label before the listing', `${CASE_OPENER}; echo "STASH: $n"; git stash list`);
  passes('a printf label with a discard in it', `${CASE_OPENER}; printf '%s\\n' "git reset --hard is refused"`);
  refuses('a call after && behind an echo', `${CASE_OPENER}; echo a && git stash`);
  refuses('a call after a pipe behind an echo', `${CASE_OPENER}; echo a | git stash`);
  refuses('a call after a semicolon behind an echo', `${CASE_OPENER}; echo a;git stash`);
  refuses('a call after a background operator behind an echo', `${CASE_OPENER}; echo a & git stash`);
  refuses('a call after a newline behind an echo', `${CASE_OPENER}\necho a\ngit stash`);
  refuses('a call in a command substitution behind an echo', `${CASE_OPENER}; echo "$(git stash)"`);
  refuses('a call in backticks behind an echo', `${CASE_OPENER}; echo \`git clean -fd\``);
  refuses('a call run by xargs, not printed', `${CASE_OPENER}; ls | xargs git clean -fd`);
  refuses('a call after a case label', 'case "$x" in a) git stash;; esac');

  // 4. git apply that only reports, on a line the gate cannot read.
  for (const flag of ['--numstat', '--stat', '--summary', '--check']) {
    passes(`git apply ${flag} beside a case statement`, `${CASE_OPENER}; git apply ${flag} hooks/p.patch`);
    passes(`git apply ${flag} beside a tab separator`, `sort -t${TAB} <(git ls-files) | git apply ${flag}`);
  }
  passes('git apply --check -v', `${CASE_OPENER}; git apply --check -v hooks/p.patch`);
  passes('git apply --stat --summary -p2', `${CASE_OPENER}; git apply --stat --summary -p2 hooks/p.patch`);
  refuses('git apply with no flag', `${CASE_OPENER}; git apply hooks/p.patch`);
  refuses('git apply --check --index', `${CASE_OPENER}; git apply --check --index hooks/p.patch`);
  refuses('git apply --numstat --apply', `${CASE_OPENER}; git apply --numstat --apply hooks/p.patch`);
  refuses('git apply --stat --reject', `${CASE_OPENER}; git apply --stat --reject hooks/p.patch`);
  refuses('git apply --check --3way', `${CASE_OPENER}; git apply --check --3way hooks/p.patch`);
  refuses('git apply --numstat --cached', `${CASE_OPENER}; git apply --numstat --cached hooks/p.patch`);
  refuses('git apply --numstat with a directory option', `${CASE_OPENER}; git apply --numstat --directory=hooks hooks/p.patch`);
  refuses('git am', `${CASE_OPENER}; git am hooks/p.mbox`);
  refuses('patch', `${CASE_OPENER}; patch -p1 < hooks/p.patch`);

  // 5. git grep of a revision is answered by q code --rev, which reads the committed files.
  const repo = adopted(false);
  identify(repo);
  mkdirSync(join(repo, 'hooks'), { recursive: true });
  writeFileSync(join(repo, 'hooks', 'a.mjs'), 'export const a = 1;\n');
  git(['add', '.'], repo);
  git(['commit', '-q', '-m', 'seed'], repo);
  git(['branch', 'origin/main'], repo);
  const gate = (command) => hook('query-gate.mjs', { tool_input: { command } }, repo);
  const refusal = (command) => gate(command);
  const revisioned = refusal('git grep -n needle origin/main -- hooks');
  ok('git grep of a revision is still refused', revisioned.code === 2);
  ok('the refusal names q code --rev with the revision and path', /code needle --rev origin\/main --path hooks/.test(revisioned.out));
  ok('the refusal does not point at --dir', !/--dir/.test(revisioned.out));
  ok('a revision named by HEAD', /--rev HEAD --path hooks/.test(refusal('git grep -n needle HEAD -- hooks').out));
  ok('a revision with no -- separator', /--rev origin\/main/.test(refusal('git grep -n needle origin/main').out));
  ok('one named file at a revision', /--rev HEAD --path hooks\/a\.mjs/.test(refusal('git grep -n needle HEAD -- hooks/a.mjs').out));
  ok('a regex pattern keeps --regex', /code 'ne\+dle' --regex --rev HEAD/.test(refusal("git grep -nE 'ne+dle' HEAD -- hooks").out));
  const working = refusal('git grep -n needle -- hooks');
  ok('a git grep of the working tree still names the working-tree form', working.code === 2 && !/--rev/.test(working.out));
  ok('a pathspec that is not a revision is no --rev', !/--rev/.test(refusal('git grep -n needle hooks').out));
} finally {
  cleanup();
}
done();
