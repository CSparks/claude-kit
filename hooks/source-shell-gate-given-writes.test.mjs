// source-shell-gate-given-writes (KIT-T2182): code given by -e, -c, a heredoc or a here-string that writes through a path
// the check cannot read is refused, as is fed code calling a method whose name it joins; reading code passes.
// Run: node hooks/source-shell-gate-given-writes.test.mjs

import { shellSourceWrites } from './lib/shell-source-write.mjs';

let fails = 0;
let passes = 0;
const check = (name, cond) => {
  if (cond) { passes++; console.log(`  ok    ${name}`); } else { fails++; console.log(`  FAIL  ${name}`); }
};
const refused = (command) => shellSourceWrites(command, { shell: 'bash' }).length > 0;

const WRITE = "require('fs').writeFileSync(process.argv[2], '')";
for (const [name, command] of [
  ['node -e through an argument', `node -e "${WRITE}" src/a.rs`],
  ['node -e copy between names with no extension', `node -e "require('fs').cp('a', 'b', f)"`],
  ['python -c on a variable path', `python -c "open(p, 'w').write('x')"`],
  ['a node heredoc', `node <<'EOF'\n${WRITE}\nEOF`],
  ['a python heredoc', `python3 - <<'EOF'\nimport sys\nopen(sys.argv[1], 'w').write('x')\nEOF`],
  ['a here-string', `node <<< "${WRITE}"`],
  ['a filled value in code that writes', `node -e "require('fs').writeFileSync('$f', '')"`],
  ['a joined method name, fed', `echo "require('fs')['write' + 'FileSync']('src/a.rs', '')" | node; ls`],
]) check(`${name} is refused`, refused(command));

for (const [name, command] of [
  ['node -e reading a filled path', `node -e "console.log(require('fs').readFileSync('$f', 'utf8'))"`],
  ['python -c reading a filled path', `python -c "print(open('$f').read())"`],
  ['node -e writing a file that is no source', `node -e "require('fs').writeFileSync('target/x.json', '{}')"`],
  ['a heredoc that only reads', `node <<'EOF'\nconsole.log(require('fs').readFileSync(process.argv[2], 'utf8'))\nEOF`],
  ['data given to an inline program by heredoc', `python -c "import sys; print(sys.stdin.read())" <<'EOF'\nopen(p, 'w')\nEOF`],
  ['a here-string of data to a script', `node tools/read.mjs <<< "$x"`],
  ['a heredoc for another program', `cat <<'EOF'\n${WRITE}\nEOF`],
]) check(`${name} is no write`, !refused(command));

console.log(`\nsource-shell-gate-given-writes: ${passes} passed, ${fails} failed`);
process.exit(fails ? 1 : 0);
