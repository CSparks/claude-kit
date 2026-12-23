// source-shell-gate-file-name-words (KIT-T2177, KIT-T2004): a write verb inside a hyphenated file name (`committed-copy.mjs`)
// is no write on a line whose every pipe ends in a reader. A real write in the same shape stays refused, and so does the
// same name on a line that feeds an interpreter or a shell.
// Run: node hooks/source-shell-gate-file-name-words.test.mjs

import { shellSourceWrites } from './lib/shell-source-write.mjs';

let fails = 0;
let passes = 0;
const check = (name, cond) => {
  if (cond) { passes++; console.log(`  ok    ${name}`); } else { fails++; console.log(`  FAIL  ${name}`); }
};
const hits = (command) => shellSourceWrites(command, { shell: 'bash' });

const LIST = 'hooks/source-shell-gate-exported-script hooks/source-shell-gate-script-run hooks/source-shell-gate-script-loop hooks/source-shell-gate-scratch hooks/source-shell-gate-outside-repo scripts/t scripts/t-refresh scripts/t-verbs scripts/t-regression-links scripts/t-framework-id';
const RUNS = `for t in ${LIST}; do (node $t.test.mjs 2>&1; echo "$t exit=$?") | grep -E 'FAIL|^✖|passed|all pass|exit=|^ℹ fail' | grep -vE '^ *(ok|PASS|✔) ' | tail -4 & done; wait; date +%H:%M`;
const DIFF = 'cd /d/dev/claude-kit && date +%H:%M && git diff --stat 6470589b -- hooks/lib/shell-source-write.mjs hooks/lib/shell-write-scan.mjs hooks/lib/committed-copy.mjs; echo "diff-end"';
// KIT-T2177's refused line, and KIT-T2004's: a q glob piped into head, then a loop of test files redirected under target/.
const RECORDED = [
  ['KIT-T2177: a diff summary, then a loop running test files', `${DIFF}; ${RUNS}`],
  ['KIT-T2004: a q glob piped into head, then a loop of test files redirected under target/', 'q file "hooks/*copy*.test.mjs" | head -5; for f in code copy-landing; do node --no-warnings hooks/$f.test.mjs 2>&1 | grep -E "FAIL|passed" | head -4; done > target/o.txt 2>&1'],
  ['a file name that starts with a write verb', `ls hooks/lib/copy-landing.mjs; ${RUNS}`],
];
for (const [name, command] of RECORDED) check(`no write: ${name}`, hits(command).length === 0);

const WRITES = [
  ['a copy onto a source file after the loop', `${DIFF}; ${RUNS}; cp a.txt hooks/lib/committed-copy.mjs`],
  ['a removal of a source file inside the group', `${DIFF}; ${RUNS.replace('echo "$t exit=$?"', 'rm hooks/lib/committed-copy.mjs')}`],
  ['the group redirected into a source file', `${DIFF}; ${RUNS.replace('tail -4 &', 'tail -4 > hooks/lib/committed-copy.mjs &')}`],
  ['an in-place edit of a source file', `${DIFF}; ${RUNS}; sed -i s/a/b/ hooks/lib/committed-copy.mjs`],
  ['code from a hyphenated file piped into node', `cat gen-copy.js | node; ${RUNS}`],
  ['a hyphenated script piped into a shell', `cat make-copy.sh | sh; ${RUNS}`],
  ['a bare write verb beside the file name', `${DIFF}; copy a.txt b.txt; ${RUNS}`],
  ['code piped into node that names the verb', `echo "require('fs').cp('a','b')" | node; ${RUNS}`],
  ['a pipe into xargs with the name', `ls hooks/lib/committed-copy.mjs | xargs node; ${RUNS}`],
  ['an input redirect from the name into node', `node < hooks/lib/committed-copy.mjs; ${RUNS}`],
];
for (const [name, command] of WRITES) check(`still refused: ${name}`, hits(command).length > 0);

console.log(`\nsource-shell-gate-file-name-words: ${passes} passed, ${fails} failed`);
process.exit(fails ? 1 : 0);
