// source-shell-gate-quoted-reader (KIT-T2006): a reader command inside a substitution inside double quotes (`echo "$(grep -cE 'FAIL|not ok' log)"`)
// feeds no interpreter, so a loop that runs test files and prints those counts is no code piped into an interpreter. A substitution whose body
// pipes, redirects, quotes twice, leads with a variable or a program that is no reader keeps the line closed, a piped interpreter is still
// refused, and a real source write is still named. Run: node hooks/source-shell-gate-quoted-reader.test.mjs

import { shellSourceWrites } from './lib/shell-source-write.mjs';

let fails = 0;
let passes = 0;
const check = (name, cond) => {
  if (cond) { passes++; console.log(`  ok    ${name}`); } else { fails++; console.log(`  FAIL  ${name}`); }
};
const hits = (command) => shellSourceWrites(command, { shell: 'bash' });

const INCIDENT = `cd /d/dev/claude-kit && for f in feed-closed code-fed-closed; do node hooks/source-shell-gate-$f.test.mjs > target/t1999/t-$f.txt 2>&1; echo "$f exit=$? $(grep -cE 'FAIL|not ok' target/t1999/t-$f.txt)"; done 2>&1`;
check('the incident line is no write', hits(INCIDENT).length === 0);

const loop = (names, body, tail = '> target/o.txt 2>&1') => `for f in ${names}; do node hooks/x-$f.test.mjs ${tail}; ${body}; done`;
const READS = [
  ['a grep count with a quoted pipe sign', `echo "$f $(grep -cE 'FAIL|not ok' target/o.txt)"`],
  ['a word count', `echo "$f $(wc -l target/o.txt)"`],
  ['a cat', 'echo "$(cat target/o.txt)"'],
  ['two substitutions in one string', `echo "$(grep -c x target/o.txt) $(grep -c y target/o.txt)"`],
  ['an exit status and a braced variable', `echo "\${f} exit=$? $(grep -c x target/o.txt)"`],
];
for (const [name, body] of READS) {
  for (const names of ['code', 'os open', 'a b']) check(`${name} in a loop over "${names}" is no write`, hits(loop(names, body)).length === 0);
}

const REFUSED = [
  ['a pipe into node inside the substitution', 'echo "$(echo x | node)"'],
  ['a pipe into python inside the substitution', 'echo "$(cat c | python3 -)"'],
  ['a pipe into a variable program inside the substitution', 'echo "$(cat c | $R -)"'],
  ['a copy onto a source file inside the substitution', 'echo "$(cp a.txt src/b.rs)"'],
  ['a redirect onto a source file inside the substitution', 'echo "$(grep x y > src/b.rs)"'],
  ['a variable-led substitution that pipes', 'echo "$($R x | grep a)"'],
  ['a substitution holding a second quote', 'echo "$(grep -c "a|b" x)"'],
  ['a backtick substitution', 'echo "`grep -c x y`"'],
  ['a nested substitution that pipes', 'echo "$(grep -c $(echo x | node) y)"'],
  ['a heredoc inside the substitution', 'echo "$(cat <<EOF\nx\nEOF\n)"'],
  ['a semicolon then a piped interpreter inside the substitution', 'echo "$(grep x y; echo a | node)"'],
  ['a code argument that comes from a reader', 'node "$(cat x.js)" | grep a'],
];
for (const [name, body] of REFUSED) {
  check(`${name} stays refused`, hits(loop('code', body)).length > 0);
}

const fed = hits(`for f in code; do echo "$(grep -c x y)"; echo x | node - ; done > target/o.txt`);
check('a piped interpreter beside a reader substitution stays refused', fed.length > 0);
check('a loop redirected onto a source file still names it', hits("for f in code; do node hooks/x.test.mjs; echo \"$(grep -cE 'a|b' x)\"; done > hooks/lib/y.mjs").some((h) => h.path === 'hooks/lib/y.mjs'));
check('a copy onto a source file after the loop still names it', hits(`${loop('code', 'echo "$(grep -c x y)"')}; cp a.txt hooks/b.mjs`).some((h) => h.path === 'hooks/b.mjs'));

console.log(`\nsource-shell-gate-quoted-reader: ${passes} passed, ${fails} failed`);
process.exit(fails ? 1 : 0);
