// source-shell-gate-quoted-code (KIT-T1670): a `>` or a tool name inside the quoted argument of a program that does not run it
// as shell (a `node -e` / `python -c` whose code cannot reach a shell, a reader such as grep) is text, not a shell write. A real
// redirect into source still blocks: plain, after `;` and `&&`, inside `( )`, inside `bash -c "..."`, after the quoted code, and
// inside inline code that can reach a shell. Run: node hooks/source-shell-gate-quoted-code.test.mjs

import { shellSourceWrites } from './lib/shell-source-write.mjs';

let fails = 0;
let passes = 0;
const check = (name, cond) => {
  if (cond) { passes++; console.log(`  ok    ${name}`); } else { fails++; console.log(`  FAIL  ${name}`); }
};
const hits = (command) => shellSourceWrites(command, { shell: 'bash' });

const INCIDENT = `cd /d/dev/road-generator && node --input-type=module -e "import { isInertCommand } from 'x.mjs'; const cs = ['( sed -i s/a/b/ src/a.rs )', '( echo x > src/a.rs )']; for (const c of cs) console.log(c);"`;
const TEXT = [
  ['the incident: node -e code holding redirect and sed -i text in its strings', INCIDENT],
  ['node -e printing redirect text', `node -e "console.log('echo x > src/a.rs')"`],
  ['python -c printing redirect text', `python -c "print('echo x > src/a.rs')"`],
  ['grep searching for redirect text', 'grep -c "echo x > src/a.rs" notes.md'],
];
for (const [name, command] of TEXT) check(`text, not a write: ${name}`, hits(command).length === 0);

const WRITES = [
  ['a plain redirect', 'echo x > src/a.rs'],
  ['a redirect after &&', 'cd x && echo x > src/a.rs'],
  ['a redirect after ;', 'true; echo x > src/a.rs'],
  ['a redirect inside ( )', '( echo x > src/a.rs )'],
  ['a redirect inside bash -c', 'bash -c "echo x > src/a.rs"'],
  ['a redirect inside pwsh -c', 'pwsh -c "echo x > src/a.rs"'],
  ['a redirect of the node call itself', 'node -e "console.log(1)" > src/a.rs'],
  ['a reader redirected into source', 'grep x notes.md > src/a.rs'],
  ['node code that runs a shell through child_process', `node -e "require('child_process').execSync('echo x > src/a.rs')"`],
  ['node code loading child_process by a computed name', `node -e "require('child_'+'process').execSync('echo x > src/a.rs')"`],
  ['node code importing child_process dynamically', `node -e "import('node:child_process').then(m => m.execSync('echo x > src/a.rs'))"`],
  ['python code that runs a shell through os.system', `python -c "import os; os.system('echo x > src/a.rs')"`],
  ['node code writing a source file itself', `node -e "require('fs').writeFileSync('src/a.rs', 'x')"`],
  ['an interpreter behind a wrapper is judged as before', `sudo node -e "console.log('echo x > src/a.rs')"`],
];
for (const [name, command] of WRITES) check(`still a write: ${name}`, hits(command).some((h) => h.path === 'src/a.rs'));

console.log(`\nsource-shell-gate-quoted-code: ${passes} passed, ${fails} failed`);
process.exit(fails ? 1 : 0);
