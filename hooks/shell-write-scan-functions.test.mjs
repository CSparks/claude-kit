#!/usr/bin/env node
// shell-write-scan-functions.test.mjs — a word that is only an ARGUMENT of a shell function the command itself defines is data,
// not a write tool (KIT-T1813): `run copy "tests/x.cpp"` calls the helper `run` with a label and a name. A function whose body
// runs its arguments, an unknown command and every real write still count.
// Run: node hooks/shell-write-scan-functions.test.mjs

import { shellSourceWrite } from './lib/shell-source-write.mjs';

let fails = 0;
let passes = 0;
const check = (name, cond) => {
  if (cond) { passes++; console.log(`  ok    ${name}`); } else { fails++; console.log(`  FAIL  ${name}`); }
};
const hit = (command) => shellSourceWrite(command, { shell: 'bash' });

const HELPER = 'run() { echo "== $1 =="; build/tests/Debug/Probe-x.exe "$2" 2>&1 | tail -5; }';
const ARGUMENTS = [
  ['a label and a quoted test name', `${HELPER}; run copy "tests/test_MelodyMotion.cpp"`],
  ['a label beside a source-looking name in single quotes', `${HELPER}; run copy 'melody leaps.rs'`],
  ['a call in a loop body', `${HELPER}; for n in a b; do run copy "src/melody.cpp"; done`],
  ['a call after &&', `${HELPER} && run copy "src/melody.cpp"`],
  ['a function declared with the function keyword', 'function run { echo "$1"; build/tests/Debug/Probe-x.exe "$2"; }; run copy "src/melody.cpp"'],
  ['a delete word as the label', `${HELPER}; run rm "src/melody.cpp"`],
  ['two helpers, each called', `${HELPER}; show() { echo "$1"; }; show mv "src/a.cpp"; run copy "src/b.cpp"`],
];
for (const [name, command] of ARGUMENTS) check(`${name} writes nothing`, hit(command) === null);

const WRITES = [
  ['a real cp onto a source path', 'cp a src/b.cpp'],
  ['a real copy onto a source path', 'copy a src/b.cpp'],
  ['a redirect onto a source path', 'echo x > src/a.cpp'],
  ['a cp after &&', 'echo hi && cp a src/b.cpp'],
  ['a cp after ;', 'echo hi; cp a src/b.cpp'],
  ['a cp after a helper definition and call', `${HELPER}; run label "x"; cp a src/b.cpp`],
  ['a cp inside a function body', 'w() { cp a src/b.cpp; }; w'],
  ['a redirect inside a function body', 'w() { echo x > src/a.cpp; }; w'],
  ['a cp inside a function body of the function keyword form', 'function w { cp a src/b.cpp; }; w'],
  ['a helper that runs its arguments', 'run() { "$@"; }; run cp a src/b.cpp'],
  ['a helper that evals its argument', 'run() { eval "$1"; }; run "cp a src/b.cpp"'],
  ['a helper that runs its first argument', 'run() { $1 $2 $3; }; run cp a src/b.cpp'],
  ['a command that is not a defined function', 'frob copy a src/b.cpp'],
  ['a substitution among a helper call arguments', `${HELPER}; run label "$(cp a src/b.cpp)"`],
  ['a function name used before it is defined', 'run copy a src/b.cpp; run() { echo "$1"; }'],
];
for (const [name, command] of WRITES) check(`${name} still counts`, hit(command) !== null);

console.log(`\n${passes} passed, ${fails} failed`);
process.exit(fails ? 1 : 0);
