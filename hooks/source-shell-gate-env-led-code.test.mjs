// source-shell-gate-env-led-code (KIT-T1962): inline `python -c` / `node -e` code after plain `NAME=value` assignments is the
// interpreter's own code, so a word such as `copy` inside its strings (a dict key, 'copy rows') is text, not a copy command.
// A real copy, a redirect, a file write or a shell reach in the same shapes still blocks. Run: node hooks/source-shell-gate-env-led-code.test.mjs

import { shellSourceWrites } from './lib/shell-source-write.mjs';

let fails = 0;
let passes = 0;
const check = (name, cond) => {
  if (cond) { passes++; console.log(`  ok    ${name}`); } else { fails++; console.log(`  FAIL  ${name}`); }
};
const hits = (command) => shellSourceWrites(command, { shell: 'bash' });

const PROBE = `PYTHONIOENCODING=utf-8 python -c "
families = {'copy': 3}
print(families['copy'])
print('copy rows', families)
"`;
const TEXT = [
  ['the incident: env-led python -c printing a dict key copy and the string copy rows', PROBE],
  ['one line', `PYTHONIOENCODING=utf-8 python -c "print({'copy': 1}, 'copy rows')"`],
  ['two assignments', `A=1 B=two python3 -c "print({'copy': 1}, 'copy rows')"`],
  ['node -e behind an assignment', `NODE_ENV=test node -e "console.log({ copy: 1 }, 'copy rows')"`],
  ['after cd and &&', `cd /d/dev/pits-compression && PYTHONIOENCODING=utf-8 python -c "print({'copy': 1}, 'copy rows')"`],
  ['no assignment (unchanged)', `python -c "print({'copy': 1}, 'copy rows')"`],
  ['a substitution written inside single quotes is not run', `python -c 'print("$(cp a.txt src/b.rs)")'`],
  ['a benign substitution beside copy text', `X=1 python -c "print('copy rows')" $(date)`],
];
for (const [name, command] of TEXT) check(`text, not a write: ${name}`, hits(command).length === 0);

const WRITES = [
  ['a real copy', 'cp a.txt src/b.rs'],
  ['a real copy behind an assignment', 'PYTHONIOENCODING=utf-8 cp a.txt src/b.rs'],
  ['python writing a source file behind an assignment', `X=1 python -c "open('src/a.rs', 'w').write('x')"`],
  ['python reaching a shell behind an assignment', `X=1 python -c "import os; os.system('cp a.txt src/a.rs')"`],
  ['a redirect of the python call behind an assignment', `X=1 python -c "print(1)" > src/a.rs`],
  ['an assignment holding a substitution stays judged as before', `X=$(date) python -c "print('copy rows')"`],
  ['a double-quoted assignment value naming python is no command', `X="python -c" cp a.txt src/b.rs`],
  ['a single-quoted assignment value naming python is no command', `X='python -c' cp a.txt src/b.rs`],
  ['a double-quoted assignment value naming node is no command', `X="node -e" cp a.txt src/b.rs`],
  ['an escaped space in an assignment value', `X=python\\ -c cp a.txt src/b.rs`],
];
for (const [name, command] of WRITES) check(`still a write: ${name}`, hits(command).length > 0);

const SUBSTITUTIONS = [
  ['a $( ) inside the double-quoted code', `python -c "print('$(cp a.txt src/b.rs)')"`],
  ['a $( ) inside the code behind an assignment', `X=1 python -c "print('$(cp a.txt src/b.rs)')"`],
  ['a $( ) after the code, unquoted', `python -c "print(1)" $(cp a.txt src/b.rs)`],
  ['a backtick substitution after the code', 'python -c "print(1)" `cp a.txt src/b.rs`'],
  ['a process substitution after the code', `python -c "print(1)" <(cp a.txt src/b.rs)`],
  ['a $( ) inside node code', `node -e "console.log('$(cp a.txt src/b.rs)')"`],
];
for (const [name, command] of SUBSTITUTIONS) check(`substitution runs: ${name}`, hits(command).some((h) => h.path === 'src/b.rs'));
check('the real copy names its destination', hits('cp a.txt src/b.rs').some((h) => h.path === 'src/b.rs'));
check('the redirect names its target', hits(`X=1 python -c "print(1)" > src/a.rs`).some((h) => h.path === 'src/a.rs'));

console.log(`\nsource-shell-gate-env-led-code: ${passes} passed, ${fails} failed`);
process.exit(fails ? 1 : 0);
