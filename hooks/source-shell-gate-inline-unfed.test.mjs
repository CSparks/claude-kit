// source-shell-gate-inline-unfed (KIT-T2024): an inline node program that loads a module by one string literal (`import('./a.mjs')`) is no more
// shell-capable than `require('./a.mjs')`, so a reader pipe elsewhere on the line no longer makes it code fed to an interpreter. Calls that
// reach a shell, a computed import, a write and every fed or grouped form stay refused or named as before.
// Run: node hooks/source-shell-gate-inline-unfed.test.mjs

import { shellSourceWrites } from './lib/shell-source-write.mjs';
import { SHELL_CAPABLE } from './lib/shell-capable-code.mjs';

let fails = 0;
let passes = 0;
const check = (name, cond) => {
  if (cond) { passes++; console.log(`  ok    ${name}`); } else { fails++; console.log(`  FAIL  ${name}`); }
};
const hits = (command) => shellSourceWrites(command, { shell: 'bash' });
const PRINT = "import('./hooks/lib/rule-block.mjs').then(m=>console.log(m.ruleBlockText().length))";

const LITERAL_LOADS = ["import('./a.mjs')", 'import("fs")', "import( 'fs' )", "import('node:path').then(p=>p.sep)", "require('./a.js')"];
const COMPUTED_LOADS = ['import(x)', "import('./'+x)", 'import(`./${x}`)', "import('a' + 'b')", 'import (process.argv[1])', "import('a', { with: x })", "import('child_process')", "require('./'+x)"];
for (const code of LITERAL_LOADS) check(`${code} is not shell capable`, !SHELL_CAPABLE.test(code));
for (const code of COMPUTED_LOADS) check(`${code} is shell capable`, SHELL_CAPABLE.test(code));

const READS = [
  ['the refused line: a q search piped to head, then an inline import that prints a length', `cd "D:/dev/claude-kit" && q code "BLOCK_MAX_CHARS" --dir hooks/rule-block.test.mjs -C 1 2>&1 | head -12; node -e "${PRINT}"`],
  ['the same without the cd', `q code "x" | head -12; node -e "${PRINT}"`],
  ['a cut and a head pipe', `q code "x" | cut -c1-80 | head -5; node -e "${PRINT}"`],
  ['a feed character in the program text', `node -e "import('./a.mjs').then(m=>console.log(1||2, 1<2))"`],
];
for (const [name, command] of READS) check(`${name} is no write`, hits(command).length === 0);

const NAMED = [
  ['an inline import that writes a source file', `q code "x" | head -12; node -e "import('fs').then(f=>f.writeFileSync('src/a.rs','x'))"`, 'src/a.rs'],
  ['an inline import that writes a computed path', `q code "x" | head -12; node -e "import('fs').then(f=>f.writeFileSync(['src','a.rs'].join('/'),'x'))"`, 'a.rs'],
  ['an inline require that writes a source file', `q code "x" | head -12; node -e "require('fs').writeFileSync('src/a.rs','x')"`, 'src/a.rs'],
  ['an inline python program that writes a source file', `q code "x" | head -12; python3 -c "import os; open('src/a.rs','w').write('x')"`, 'src/a.rs'],
  ['a print followed by a redirect onto a source file', `q code "x" | head -12; node -e "${PRINT}" > src/a.rs`, 'src/a.rs'],
  ['a grouped print redirected onto a source file', `q code "x" | head -12; (node -e "${PRINT}") > src/a.rs`, 'src/a.rs'],
];
for (const [name, command, path] of NAMED) check(`${name} still names the file`, hits(command).some((h) => h.path === path));

const REFUSED = [
  ['a program that runs a shell command through tee', `q code "x" | head -12; node -e "require('child_process').execSync('echo hi | tee ' + 'src/' + 'a.rs')"`],
  ['a program that spawns a shell', `q code "x" | head -12; node -e "require('child_process').spawn('sh',['-c',process.argv[1]])" "echo x > src/a.rs"`],
  ['a program that evaluates an argument', `q code "x" | head -12; node -e "eval(process.argv[1])" "require('fs').writeFileSync('src/a.rs','x')"`],
  ['a shell-reaching program that writes through an argument path', `q code "x" | head -12; node -e "require('child_process').execSync('echo x > ' + process.argv[1])" src/a.rs`],
  ['a literal import fed by a pipe', `cat c.js | node -e "${PRINT}" > target/o.txt`],
  ['a literal import whose output feeds a second interpreter', `node -e "${PRINT}" | node > target/o.txt`],
  ['a literal import fed through a group', `echo x | (node -e "${PRINT}") > target/o.txt`],
  ['a literal import beside a second interpreter fed by a pipe', `q code "x" | head -3; node -e "${PRINT}"; echo y | node > target/o.txt`],
  ['a literal import run inside a substitution', `q code "x" | head -3; echo $(node -e "${PRINT}") > target/o.txt`],
  ['a literal import holding a substitution', `q code "x" | head -3; node -e "$(cat x.js) ${PRINT}" > target/o.txt`],
];
for (const [name, command] of REFUSED) check(`${name} stays refused`, hits(command).length > 0);

console.log(`\nsource-shell-gate-inline-unfed: ${passes} passed, ${fails} failed`);
process.exit(fails ? 1 : 0);
