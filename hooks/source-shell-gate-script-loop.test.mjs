// source-shell-gate-script-loop (KIT-T2004): a for loop that runs node test files, pipes their output to readers and redirects the
// result under target/ writes only target/. A bare node flag before the script file and a loop's do-led segment are script runs the
// way a plain `node a.mjs` is (KIT-T2003); the names in the loop list are text. A flag that takes code or a module, a script word
// that is a variable or a substitution, a shell wrapper and a fed interpreter stay refused, and a real source write is still named.
// Run: node hooks/source-shell-gate-script-loop.test.mjs

import { shellSourceWrites } from './lib/shell-source-write.mjs';

let fails = 0;
let passes = 0;
const check = (name, cond) => {
  if (cond) { passes++; console.log(`  ok    ${name}`); } else { fails++; console.log(`  FAIL  ${name}`); }
};
const hits = (command) => shellSourceWrites(command, { shell: 'bash' });
const loop = (names, out) => `for f in ${names}; do echo "== $f"; timeout 50 node --no-warnings hooks/$f.test.mjs 2>&1 | grep -E "FAIL|passed|failed" | head -4; done > ${out} 2>&1; echo end`;

const NAME_LISTS = [
  'hand-write-timeout hand-write-restore source-shell-gate-quoted-code',
  'code',
  'os sys open',
  'eval exec import subprocess',
  'a b c',
];
for (const names of NAME_LISTS) {
  check(`a loop over "${names}" that runs test files and redirects under target/ is no write`, hits(loop(names, 'target/t1901/out.txt')).length === 0);
}

const TEST_RUN_LINE = 'cd "D:/dev/claude-kit" && powershell -NoProfile -Command "(Get-CimInstance Win32_Processor | Measure-Object -Property LoadPercentage -Average).Average"; RG_UNATTENDED=1 timeout 150 node --no-warnings --test scripts/broker/run-window.test.mjs > target/t2012-window.out 2>&1; echo exit $?; q code "^# (pass|fail)|not ok" --regex --dir target/t2012-window.out 2>&1 | cut -c1-200 | head';
const READS = [
  ['a node file with a bare flag piped to a reader and redirected under target/', 'node --no-warnings hooks/a.test.mjs 2>&1 | grep -E "FAIL" | head -4 > target/o.txt'],
  ['a timeout-led node file with a bare flag', 'timeout 40 node --no-warnings hooks/a.test.mjs | grep code > target/o.txt'],
  ['a loop without the timeout', 'for f in a b; do node hooks/$f.test.mjs 2>&1 | grep FAIL | head -4; done > target/o.txt'],
  ['a python file with a bare flag', 'python -I tool.py | grep os > target/o.txt'],
  ['a node test file run with --test', 'node --no-warnings --test scripts/broker/a.test.mjs 2>&1 | grep -E "^# (pass|fail)" | head -4 > target/o.txt'],
  ['a --test loop over test files', 'for f in a b; do node --test scripts/broker/$f.test.mjs 2>&1 | grep -E "^# (pass|fail)" | head -4; done > target/o.txt'],
  ['the refused line: a powershell command string with a pipe sign, a --test run and a q search of its log', TEST_RUN_LINE],
];
for (const [name, command] of READS) check(`${name} is no write`, hits(command).length === 0);

const SOURCE_FILE = [
  ['a loop redirected onto a source file', loop('code', 'hooks/lib/x.mjs'), 'hooks/lib/x.mjs'],
  ['a loop followed by a copy onto a source file', `${loop('a', 'target/o.txt')}; cp a.txt hooks/b.mjs`, 'hooks/b.mjs'],
  ['a --test run redirected onto a source file', 'node --test scripts/broker/a.test.mjs 2>&1 | grep -E "^# (pass|fail)" > hooks/lib/y.mjs', 'hooks/lib/y.mjs'],
  ['the refused line redirected onto a source file', TEST_RUN_LINE.replace('target/t2012-window.out 2>&1;', 'hooks/lib/y.mjs 2>&1;'), 'hooks/lib/y.mjs'],
];
for (const [name, command, path] of SOURCE_FILE) check(`${name} still names the source file`, hits(command).some((h) => h.path === path));

const AMBIGUOUS = [
  ['an eval flag', 'node --eval x.mjs'],
  ['a print flag', 'node -p x.mjs'],
  ['a flag with a value', 'node -r dotenv/config'],
  ['a variable as the script word', 'node $f'],
  ['a substitution as the script word', 'node $(echo a.mjs)'],
  ['a stdin dash', 'node -'],
  ['a shell wrapper whose program is node', 'sh -c node a.mjs'],
  ['a fed interpreter after a read', 'node a.mjs | grep a | node'],
  ['a python module run', 'python -m pytest'],
  ['--test with no test file', 'node --test'],
  ['--test with an inline program', 'node --test -e x.mjs'],
  ['--test with a variable as the test file', 'node --test $f'],
  ['--test with a stdin dash', 'node --test -'],
  ['--test with a reporter flag that takes a value', 'node --test --test-reporter spec'],
];
for (const [name, run] of AMBIGUOUS) {
  const command = `for f in code; do ${run} | grep a; done > target/o.txt`;
  check(`${name} stays refused`, hits(command).some((h) => h.ambiguous));
}

console.log(`\nsource-shell-gate-script-loop: ${passes} passed, ${fails} failed`);
process.exit(fails ? 1 : 0);
