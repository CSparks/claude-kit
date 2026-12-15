// source-shell-gate-substitution-code (KIT-T1965): a command substitution runs wherever it sits, so a segment judged by its leader
// (a reader, git, a kit tool, a builds launcher, inline interpreter code) still has each substitution judged as a command of
// its own, with the variables and leader values of the segment around it. PowerShell groups and `$(...)` are not read by
// bash rules: a segment holding one has every word judged. A redirect before an interpreter word is no command word.
// Run: node hooks/source-shell-gate-substitution-code.test.mjs

import { shellSourceWrites } from './lib/shell-source-write.mjs';

let fails = 0;
let passes = 0;
const check = (name, cond) => {
  if (cond) { passes++; console.log(`  ok    ${name}`); } else { fails++; console.log(`  FAIL  ${name}`); }
};
const hits = (command, shell = 'bash') => shellSourceWrites(command, { shell });
const lands = (command, shell) => hits(command, shell).some((h) => h.path === 'src/b.rs');

const RUNS = [
  ['a reader with a $( )', 'grep x $(cp a.txt src/b.rs)'],
  ['a reader with a double-quoted $( )', 'grep x "$(cp a.txt src/b.rs)"'],
  ['a reader with a backtick substitution', 'cat `cp a.txt src/b.rs`'],
  ['a git call with a $( )', 'git log $(cp a.txt src/b.rs)'],
  ['a kit tool with a $( )', 'q code $(cp a.txt src/b.rs)'],
  ['a kit tool with a double-quoted $( )', 'q code "$(cp a.txt src/b.rs)"'],
  ['a substitution nested under a reader', 'grep x $(echo $(cp a.txt src/b.rs))'],
  ['a builds launcher with a $( ) after its command', 'builds --run "echo hi" $(cp a.txt src/b.rs)'],
  ['a leader variable the enclosing segment knows', 'C=cp; echo $($C a.txt src/b.rs)'],
];
for (const [name, command] of RUNS) check(`substitution runs: ${name}`, lands(command));
check('an unresolved variable operand inside a reader substitution is a hit', hits('X=src/b.rs; grep x $(cp a.txt $X)').length > 0);

const TEXT = [
  ['a reader searching for copy text', 'grep copy notes.md'],
  ['a git search for copy text', 'git log --grep "copy rows"'],
  ['a kit search for copy text', 'q code "copy rows"'],
  ['a substitution written inside single quotes', `grep '$(cp a.txt src/b.rs)' notes.md`],
  ['a grouped inline interpreter call', `(python -c "print('copy rows')")`],
  ['a braced inline interpreter call', `{ python -c "print('copy rows')"; }`],
];
for (const [name, command] of TEXT) check(`text, not a write: ${name}`, hits(command).length === 0);

const POWERSHELL_RUNS = [
  ['echo of a group', 'echo (cp a.txt src/b.rs)'],
  ['echo of an array subexpression', 'echo @(cp a.txt src/b.rs)'],
  ['echo of a subexpression', 'echo $(cp a.txt src/b.rs)'],
  ['inline python beside a group', 'python -c "print(1)" (cp a.txt src/b.rs)'],
  ['inline python with a subexpression in its string', `python -c "print('$(cp a.txt src/b.rs)')"`],
  ['a reader beside a group', 'Get-Content (cp a.txt src/b.rs)'],
  ['a backslash is no escape', 'python -c "print(1)" \\$(cp a.txt src/b.rs)'],
];
for (const [name, command] of POWERSHELL_RUNS) check(`powershell runs code: ${name}`, hits(command, 'powershell').length > 0);
const POWERSHELL_TEXT = [
  ['inline python printing copy text', `python -c "print('copy rows')"`],
  ['echo of copy text', 'echo "copy rows"'],
];
for (const [name, command] of POWERSHELL_TEXT) check(`powershell text, not a write: ${name}`, hits(command, 'powershell').length === 0);

const REDIRECTED = [
  ['a redirect target named python', 'X=1 >python sh -c "cp a.txt src/b.rs"'],
  ['a bare redirect target named python', '>python sh -c "cp a.txt src/b.rs"'],
  ['an input redirect named python', 'X=1 <python sh -c "cp a.txt src/b.rs"'],
];
for (const [name, command] of REDIRECTED) check(`not interpreter code: ${name}`, lands(command));

console.log(`\nsource-shell-gate-substitution-code: ${passes} passed, ${fails} failed`);
process.exit(fails ? 1 : 0);
