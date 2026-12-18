// source-shell-gate-shell-script (KIT-T2116): a shell script file run by bash, sh, zsh, dash or ksh is judged by its body, as a heredoc
// body is: a write of a source file in it refuses the run, and so does `git merge-file` into one. A script that writes only build
// output, scratch or nothing passes, and so does `git merge-file -p`. Scripts are read through the scratch-script reader (the temp dir).
// Run: node hooks/source-shell-gate-shell-script.test.mjs

import { execFileSync, spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { shellSourceWrites } from './lib/shell-source-write.mjs';

let fails = 0;
let passes = 0;
const check = (name, cond, detail = '') => {
  if (cond) { passes++; console.log(`  ok    ${name}`); } else { fails++; console.log(`  FAIL  ${name} ${detail}`); }
};

const SCRIPTS = {
  '/s/merge.sh': 'set -e\ngit merge-file src/a.cpp base.cpp other.cpp\ngit merge-file src/b.cpp base.cpp other.cpp\n',
  '/s/redirect.sh': 'echo x > src/a.cpp\n',
  '/s/copy.sh': 'cp other.cpp src/a.cpp\n',
  '/s/sed.sh': 'sed -i s/a/b/ src/a.cpp\n',
  '/s/loop.sh': 'for f in a b; do echo $f >> src/$f.cpp; done\n',
  '/s/cd.sh': 'cd src\necho x > a.cpp\n',
  '/s/build.sh': 'cp target/debug/p.exe target/q.exe\necho done > target/log.txt\n',
  '/s/read.sh': 'cat src/a.cpp | wc -l\ngit merge-file -p src/a.cpp base.cpp other.cpp > target/merged.txt\n',
  '/s/again.sh': 'bash /s/again.sh\n',
  '/s/nested.sh': 'bash /s/redirect.sh\n',
};
const readScript = (path) => SCRIPTS[path.replace(/\\/g, '/')] || '';
const hits = (command) => shellSourceWrites(command, { shell: 'bash', readScript }).filter((h) => !h.outsideTo);

const REFUSED = [
  ['git merge-file into two tracked files', 'bash /s/merge.sh'],
  ['a redirect', 'sh /s/redirect.sh'],
  ['a copy over a source file', 'zsh /s/copy.sh'],
  ['an in-place sed', 'dash /s/sed.sh'],
  ['a write in a loop', 'ksh /s/loop.sh'],
  ['a cd into the source folder first', 'bash /s/cd.sh'],
  ['bash with an option before the script', 'bash -e /s/redirect.sh'],
  ['a script that runs another script', 'bash /s/nested.sh'],
  ['a script run after a plain command', 'cd /repo && bash /s/merge.sh'],
  ['the script run with arguments', 'bash /s/redirect.sh one two'],
  ['git merge-file typed directly', 'git merge-file src/a.cpp base.cpp other.cpp'],
];
for (const [name, command] of REFUSED) check(`refused: ${name}`, hits(command).length > 0, command);

const PASSED = [
  ['a script that writes only build output', 'bash /s/build.sh'],
  ['a script that only reads, and merges to stdout', 'bash /s/read.sh'],
  ['a script that does not exist or cannot be read', 'bash /s/missing.sh'],
  ['a script that runs itself', 'bash /s/again.sh'],
  ['an inline command string', 'bash -c "echo hi"'],
  ['git merge-file to stdout', 'git merge-file -p src/a.cpp base.cpp other.cpp > target/m.txt'],
  ['git merge-file --stdout', 'git merge-file --stdout src/a.cpp base.cpp other.cpp > target/m.txt'],
  ['a commit message that names git merge-file and a source path', 'git commit -m "use git merge-file src/a.cpp for this"'],
  ['git merge-file into a build folder', 'git merge-file target/a.cpp base.cpp other.cpp'],
];
for (const [name, command] of PASSED) check(`passes: ${name}`, hits(command).length === 0, command);

const repo = mkdtempSync(join(tmpdir(), 'kit-shellscript-'));
try {
  execFileSync('git', ['init', '-q'], { cwd: repo });
  mkdirSync(join(repo, '.ai'));
  mkdirSync(join(repo, 'src'));
  writeFileSync(join(repo, 'src', 'a.cpp'), 'int x;\n');
  const scratch = mkdtempSync(join(tmpdir(), 'kit-shellscript-s-'));
  const script = join(scratch, 'merge_in_place.sh').replace(/\\/g, '/');
  writeFileSync(script, 'git merge-file src/a.cpp base.cpp other.cpp\n');
  const gate = fileURLToPath(new URL('./source-shell-gate.mjs', import.meta.url));
  const run = (command) => spawnSync(process.execPath, [gate], { cwd: repo, input: JSON.stringify({ session_id: 'S1', tool_name: 'Bash', tool_input: { command } }), encoding: 'utf8' });
  const blocked = run(`bash ${script}`);
  check('the gate refuses a scratch script that merge-files a tracked source file', blocked.status === 2 && /source-shell-write/.test(blocked.stderr), blocked.stderr.slice(0, 200));
  writeFileSync(script, 'echo hi > target/log.txt\n');
  check('the gate passes a scratch script that writes only build output', run(`bash ${script}`).status === 0);
  rmSync(scratch, { recursive: true, force: true });
} finally {
  rmSync(repo, { recursive: true, force: true });
}

console.log(`\nsource-shell-gate-shell-script: ${passes} passed, ${fails} failed`);
process.exit(fails ? 1 : 0);
