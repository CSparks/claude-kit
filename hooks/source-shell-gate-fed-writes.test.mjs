// source-shell-gate-fed-writes (KIT-T2178): code echoed or printed into node, python or perl that writes a source file is
// refused; code that only reads, fed the same way, passes. Where the check cannot tell what a write touches, it refuses.
// Run: node hooks/source-shell-gate-fed-writes.test.mjs

import { shellSourceWrites } from './lib/shell-source-write.mjs';

let fails = 0;
let passes = 0;
const check = (name, cond) => {
  if (cond) { passes++; console.log(`  ok    ${name}`); } else { fails++; console.log(`  FAIL  ${name}`); }
};
const hits = (command) => shellSourceWrites(command, { shell: 'bash' });

const node = (code) => `echo "${code}" | node; ls hooks/lib/x.mjs`;
const NODE_WRITES = [
  ['cp onto a source file', "require('fs').cp('a', 'src/a.rs', ()=>0)"],
  ['cp between names with no extension', "require('fs').cp('a', 'b', ()=>0)"],
  ['cpSync', "require('fs').cpSync('a', 'src/a.rs')"],
  ['copyFileSync', "require('fs').copyFileSync('a', 'src/a.rs')"],
  ['promises.copyFile', "require('fs').promises.copyFile('a', 'src/a.rs')"],
  ['writeFileSync', "require('fs').writeFileSync('src/a.rs', '')"],
  ['appendFileSync', "require('fs').appendFileSync('src/a.rs', '')"],
  ['createWriteStream', "require('fs').createWriteStream('src/a.rs')"],
  ['renameSync', "require('fs').renameSync('a', 'src/a.rs')"],
  ['rmSync', "require('fs').rmSync('src/a.rs')"],
  ['truncateSync', "require('fs').truncateSync('src/a.rs')"],
  ['symlinkSync', "require('fs').symlinkSync('a', 'src/a.rs')"],
  ['openSync', "require('fs').openSync('src/a.rs', 'w')"],
  ['a path built from parts', "require('fs').writeFileSync(['src', 'a'].join('/') + '.rs', '')"],
  ['a path from an argument', "require('fs').writeFileSync(process.argv[2], '')"],
];
for (const [name, code] of NODE_WRITES) check(`echoed node: ${name} is refused`, hits(node(code)).length > 0);

const OTHERS = [
  ['printf into node', `printf '%s' "require('fs').copyFileSync('a', 'src/a.rs')" | node; ls`],
  ['python open for writing', `echo "open('src/a.py', 'w').write('x')" | python; ls`],
  ['python shutil.copy', `echo "import shutil; shutil.copy('a', 'src/a.py')" | python; ls`],
  ['python pathlib write_text', `echo "from pathlib import Path; Path('src/a.py').write_text('x')" | python3 -; ls`],
  ['python os.replace', `echo "import os; os.replace('a', 'src/a.py')" | python; ls`],
  ['python shutil.copy, names with no extension', `echo "import shutil; shutil.copy('a', 'b')" | python; ls`],
  ['perl open for writing', `echo "open(F, '>src/a.pl'); print F 1" | perl; ls`],
  ['perl rename', `echo "rename('a', 'src/a.rs')" | perl; ls`],
  ['perl unlink', `echo "unlink('src/a.rs')" | perl; ls`],
  ['perl File::Copy', `echo "use File::Copy; copy('a', 'src/a.rs')" | perl; ls`],
  ['perl through printf', `printf '%s' "unlink 'src/a.rs';" | perl; ls`],
];
for (const [name, command] of OTHERS) check(`${name} is refused`, hits(command).length > 0);

const READS = [
  ['node reading a file', node("console.log(require('fs').readFileSync('src/a.rs', 'utf8'))")],
  ['node listing a folder', node("console.log(require('fs').readdirSync('src'))")],
  ['node arithmetic', node('console.log(1 + 1)')],
  ['python reading a file', `echo "print(open('src/a.py').read())" | python; ls`],
  ['python arithmetic', `echo "print(1 + 1)" | python; ls`],
  ['perl printing', `echo "print 1" | perl; ls`],
  ['node writing a file that is no source', node("require('fs').writeFileSync('target/x.json', '{}')")],
  ['python writing a file that is no source', `echo "open('target/out.txt', 'w').write('x')" | python; ls`],
  ['perl with a pragma', `echo "use strict; print 1" | perl; ls`],
  ['a heredoc program beside an echoed exit code', `node - <<'EOF'\nconsole.log(1)\nEOF\necho "exit=$?"; ls | wc -l`],
  ['an echoed line before an unrelated pipeline', `echo "start $x"; cat tools/gen.js | node`],
  ['data piped into a script file', `echo '{"a": 1}' | node tools/read.mjs; ls`],
  ['data piped into an inline program', `echo "$x" | python -c "import sys; print(sys.stdin.read())"`],
];
for (const [name, command] of READS) check(`${name} is no write`, hits(command).length === 0);

const W = "require('fs').writeFileSync(process.argv[2], '')";
const SHAPES = [
  ['a variable in the path', `echo "require('fs').writeFileSync('$p', '')" | node; ls`],
  ['code from a variable', `x=1; echo "$x" | node; ls`],
  ['a quoted and a filled part', `echo 'console.log(1);'"$x" | node; ls`],
  ['a subshell printing', `(echo "${W}") | node; ls`],
  ['a subshell running', `echo "${W}" | (node); ls`],
  ['a brace group', `{ echo "${W}"; } | node; ls`],
  ['an env assignment', `echo "${W}" | FOO=1 node; ls`],
  ['env', `echo "${W}" | env node; ls`],
  ['a cat between', `echo "${W}" | cat | node; ls`],
  ['a line break after the pipe', `echo "${W}" |\nnode; ls`],
  ['inside bash -c', `bash -c "echo \\"require('fs').cp('a', 'b', f)\\" | node; ls"`],
  ['node writing through openSync and a variable', node("require('fs').openSync(p, 'w')")],
  ['python open on a variable', `echo "open(p, 'w').write('x')" | python; ls`],
  ['python open with a mode keyword', `echo "open('src/a.py', mode='w').write('x')" | python; ls`],
  ['perl read-write open', `echo "open(F, '+<', 'src/a.rs'); print F 1" | perl; ls`],
  ['perl pipe open', `echo "open(F, '|-', 'tee src/a.rs')" | perl; ls`],
  ['perl IO::File', `echo "use IO::File; IO::File->new('src/a.rs','w')" | perl; ls`],
  ['perl object write', `echo "path('src/a.rs')->spew('x')" | perl; ls`],
  ['perl do', `echo "do 'x.pl'" | perl; ls`],
];
SHAPES.push(
  ['an argument after node -', `echo "${W}" | node - src/a.rs; ls`],
  ['an argument after python -', `echo "open(p, 'w').write('x')" | python3 - x; ls`],
  ['an argument after perl -', `echo "unlink 'src/a.rs'" | perl - x; ls`],
  ['node with a preloaded module', `echo "${W}" | node -r ./x.cjs; ls`],
  ['an argument after /dev/stdin', `echo "${W}" | node /dev/stdin src/a.rs; ls`],
);
SHAPES.push(
  ['python -E, which still reads stdin', `echo "open(p, 'w').write('x')" | python -E; ls`],
  ['python -E with an argument', `echo "open(p, 'w').write('x')" | python3 -E - x; ls`],
  ['perl -n, which still reads its program from stdin', `echo "END{unlink 'src/a.rs'}" | perl -n; ls`],
);
const py = (code) => `echo "${code}" | python; ls`;
SHAPES.push(
  ['unlinkSync', node("require('fs').unlinkSync('src/a.rs')")],
  ['writeFile with a callback', node("require('fs').writeFile('src/a.rs', '', f)")],
  ['fs/promises writeFile', node("require('fs/promises').writeFile('src/a.rs', '')")],
  ['linkSync', node("require('fs').linkSync('a', 'src/a.rs')")],
  ['a renamed binding', node("const { writeFileSync: w } = require('fs'); w('src/a.rs', '')")],
  ['os.remove', py("os.remove('src/a.py')")],
  ['shutil.move', py("shutil.move('a', 'src/a.py')")],
  ['Path.open for writing', py("Path('src/a.py').open('w')")],
  ['Path.unlink', py("Path('src/a.py').unlink()")],
  ['a renamed module', py("import shutil as s; s.copy('a', 'src/a.py')")],
);
for (const [name, command] of SHAPES) check(`${name} is refused`, hits(command).length > 0);
check('data piped into perl -lne is no write', hits(`echo "a->b" | perl -lne 'print'; ls`).length === 0);
check('data piped into python -m is no write', hits(`echo "open(p, 'w')" | python -m json.tool; ls`).length === 0);
for (const shell of ['', 'powershell']) {
  check(`shell ${shell || 'unknown'}: an echoed write is refused`, shellSourceWrites(`echo "${W}" | node; ls`, { shell }).length > 0);
}
check('powershell: a bare string fed to node is refused', shellSourceWrites(`"require('fs').writeFileSync('src/a.rs', '')" | node`, { shell: 'powershell' }).length > 0);
check('powershell: reading code fed to node is no write', shellSourceWrites(`"console.log(1)" | node`, { shell: 'powershell' }).length === 0);
check('perl reading a file is no write', hits(`echo "open(F, '<', 'src/a.rs'); print <F>" | perl; ls`).length === 0);

console.log(`\nsource-shell-gate-fed-writes: ${passes} passed, ${fails} failed`);
process.exit(fails ? 1 : 0);
