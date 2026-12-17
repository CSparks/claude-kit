// source-shell-gate-inline-unfed (KIT-T2024): an inline node or python program that can load code (import(), require of a computed name) on a line
// where nothing is fed (every pipe ends in a reader, no heredoc, `<`, group or substitution) is judged as it is without those pipes: as shell text
// by the normal scan, so a read-only print passes and a write is still named. A fed interpreter, a program holding a substitution and a write stay refused.
// Run: node hooks/source-shell-gate-inline-unfed.test.mjs

import { shellSourceWrites } from './lib/shell-source-write.mjs';

let fails = 0;
let passes = 0;
const check = (name, cond) => {
  if (cond) { passes++; console.log(`  ok    ${name}`); } else { fails++; console.log(`  FAIL  ${name}`); }
};
const hits = (command) => shellSourceWrites(command, { shell: 'bash' });
const PRINT = "import('./hooks/lib/rule-block.mjs').then(m=>console.log(m.ruleBlockText().length))";

const READS = [
  ['the refused line: a q search piped to head, then an inline import that prints a length', `cd "D:/dev/claude-kit" && q code "BLOCK_MAX_CHARS" --dir hooks/rule-block.test.mjs -C 1 2>&1 | head -12; node -e "${PRINT}"`],
  ['the same without the cd', `q code "x" | head -12; node -e "${PRINT}"`],
  ['a cut and a head pipe', `q code "x" | cut -c1-80 | head -5; node -e "${PRINT}"`],
  ['a node script run to a scratch file, then a listing through grep and tr', 'node hooks/a.test.mjs > target/o.txt 2>&1; ls hooks | grep -E "a|b" | tr "\\n" " "'],
  ['a python program with a loaded module', 'q code "x" | head -3; python3 -c "import importlib; print(importlib.__name__)"'],
  ['a require of a computed name that only prints', 'q code "x" | head -3; node -e "console.log(require(process.argv[1]).length)" ./a.json'],
];
for (const [name, command] of READS) check(`${name} is no write`, hits(command).length === 0);

const WRITES = [
  ['an inline import that writes a source file', `q code "x" | head -12; node -e "import('fs').then(f=>f.writeFileSync('src/a.rs','x'))"`, 'src/a.rs'],
  ['an inline require that writes a source file', `q code "x" | head -12; node -e "require('fs').writeFileSync('src/a.rs','x')"`, 'src/a.rs'],
  ['an inline python program that writes a source file', `q code "x" | head -12; python3 -c "import os; open('src/a.rs','w').write('x')"`, 'src/a.rs'],
  ['a print followed by a redirect onto a source file', `q code "x" | head -12; node -e "${PRINT}" > src/a.rs`, 'src/a.rs'],
];
for (const [name, command, path] of WRITES) check(`${name} still names the file`, hits(command).some((h) => h.path === path));

const REFUSED = [
  ['an inline import fed by a pipe', `cat c.js | node -e "${PRINT}" > target/o.txt`],
  ['an inline import whose output feeds a second interpreter', `node -e "${PRINT}" | node > target/o.txt`],
  ['an inline import inside a group', `q code "x" | head -3; (node -e "${PRINT}") > target/o.txt`],
  ['an inline import fed through a group', `echo x | (node -e "${PRINT}") > target/o.txt`],
  ['an inline import beside a second interpreter fed by a pipe', `q code "x" | head -3; node -e "${PRINT}"; echo y | node > target/o.txt`],
  ['an inline import whose program names an interpreter', `q code "x" | head -3; node -e "import('./a.mjs').then(()=>run('node'))" > target/o.txt`],
  ['an inline import run inside a substitution', `q code "x" | head -3; echo $(node -e "${PRINT}") > target/o.txt`],
  ['an inline import holding a substitution', `q code "x" | head -3; node -e "$(cat x.js) ${PRINT}" > target/o.txt`],
  ['a reader pipe into a shell beside the inline import', `q code "x" | sh; node -e "${PRINT}" > target/o.txt`],
];
for (const [name, command] of REFUSED) check(`${name} stays refused`, hits(command).length > 0);

console.log(`\nsource-shell-gate-inline-unfed: ${passes} passed, ${fails} failed`);
process.exit(fails ? 1 : 0);
