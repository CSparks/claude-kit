#!/usr/bin/env node
// shell-write-scan-in-place.test.mjs — every in-place edit of a source file by a shell tool is a hand write (KIT-T1947):
// sed and perl with -i in any spelling (a backup suffix included), awk with the inplace library, tee and the redirects.
// Read-only calls (`sed -n`, a plain `awk`) and paths outside the source tree pass.
// Run: node hooks/shell-write-scan-in-place.test.mjs

import { join } from 'node:path';
import { tmpdir } from 'node:os';
import { shellSourceWrite } from './lib/shell-source-write.mjs';

let fails = 0;
let passes = 0;
const check = (name, cond) => {
  if (cond) { passes++; console.log(`  ok    ${name}`); } else { fails++; console.log(`  FAIL  ${name}`); }
};
const hit = (command) => shellSourceWrite(command, { shell: 'bash' });
const FILE = 'rust/pits-container/tests/parity_verify.rs';

const WRITES = [
  ['sed -i', `sed -i 's/a/b/' ${FILE}`],
  ['sed --in-place', `sed --in-place 's/a/b/' ${FILE}`],
  ['sed --in-place with a suffix', `sed --in-place=.bak 's/a/b/' ${FILE}`],
  ['sed -i with a dotted suffix', `sed -i.bak 's/a/b/' ${FILE}`],
  ['sed -i with a tilde suffix', `sed -i~ 's/a/b/' ${FILE}`],
  ['sed -i with an underscore suffix', `sed -i_orig 's/a/b/' ${FILE}`],
  ['sed -i.bak before -e', `sed -i.bak -e 's/a/b/' ${FILE}`],
  ['sed -E -i.bak', `sed -E -i.bak 's/a+/b/' ${FILE}`],
  ['sed -ri', `sed -ri 's/a/b/' ${FILE}`],
  ['perl -pi', `perl -pi -e 's/a/b/' ${FILE}`],
  ['perl -i.bak', `perl -i.bak -pe 's/a/b/' ${FILE}`],
  ['perl -i -pe', `perl -i -pe 's/a/b/' ${FILE}`],
  ['awk -i inplace', `awk -i inplace '{ sub(/a/, "b"); print }' ${FILE}`],
  ['gawk -i inplace', `gawk -i inplace '{ print }' ${FILE}`],
  ['gawk -iinplace', `gawk -iinplace '{ print }' ${FILE}`],
  ['gawk -biinplace (a letter before the i)', `gawk -biinplace '{ print }' ${FILE}`],
  ['awk -vx=1 -iinplace', `awk -vx=1 -iinplace '{ print }' ${FILE}`],
  ['awk -v x=1 -i inplace', `awk -v x=1 -i inplace '{ print }' ${FILE}`],
  ['ambiguous-quoting gawk -biinplace', `echo "it ; gawk -biinplace '{ print }' ${FILE}`],
  ['gawk --include inplace',`gawk --include inplace '{ print }' ${FILE}`],
  ['gawk --include=inplace', `gawk --include=inplace '{ print }' ${FILE}`],
  ['awk with an @include of inplace', `gawk '@include "inplace"; { print }' ${FILE}`],
  ['awk in place after a cd', `cd rust/pits-container && awk -i inplace '{ print }' tests/parity_verify.rs`],
  ['sed -i after a pipe segment', `echo x | sed -i.bak 's/a/b/' ${FILE}`],
  ['perl -0pi', `perl -0pi -e 's/a/b/' ${FILE}`],
  ['perl -0777pi', `perl -0777pi -e 's/a/b/' ${FILE}`],
  ['perl -0777 -pi.bak', `perl -0777 -pi.bak -e 's/a/b/' ${FILE}`],
  ['sed -i with a digit in the cluster', `sed -s1i 's/a/b/' ${FILE}`],
  ['sed --in-pl', `sed --in-pl 's/a/b/' ${FILE}`],
  ['sed --in-place abbreviated to --in', `sed --in 's/a/b/' ${FILE}`],
  ['sed --i=.bak', `sed --i=.bak 's/a/b/' ${FILE}`],
  ['sed -i quoted', `sed '-i' 's/a/b/' ${FILE}`],
  ['sed - and i split by quotes', `sed -"i" 's/a/b/' ${FILE}`],
  ['gawk with the library name split by quotes', `gawk -i in""place '{ print }' ${FILE}`],
  ['gawk with a directory and suffix on the library', `gawk -i ./inplace.awk '{ print }' ${FILE}`],
  ['gawk with --inc abbreviated', `gawk --inc inplace '{ print }' ${FILE}`],
  ['gawk --include with a path', `gawk --include=lib/inplace '{ print }' ${FILE}`],
  ['an ambiguous-quoting gawk -i inplace', `echo "it ; gawk -i inplace '{ print }' ${FILE}`],
  ['an ambiguous-quoting awk with the inplace library', `echo "it ; awk --include inplace '{ print }' ${FILE}`],
  ['tee', `echo x | tee ${FILE}`],
  ['tee -a', `echo x | tee -a ${FILE}`],
  ['an overwrite redirect', `echo x > ${FILE}`],
  ['an append redirect', `echo x >> ${FILE}`],
];
for (const [name, command] of WRITES) check(`${name} is a hand write`, hit(command) !== null);

const PASSES = [
  ['sed -n', `sed -n '1,5p' ${FILE}`],
  ['sed -n with -e', `sed -n -e '/a/p' ${FILE}`],
  ['sed printing to stdout', `sed 's/a/b/' ${FILE}`],
  ['sed -E to stdout', `sed -E 's/a+/b/' ${FILE}`],
  ['a plain awk', `awk '{ print $1 }' ${FILE}`],
  ['awk with a variable assignment', `awk -v x=1 '{ print x }' ${FILE}`],
  ['a plain perl one-liner', `perl -ne 'print if /a/' ${FILE}`],
  ['perl -Mwarnings read-only', `perl -Mwarnings -ne 'print if /a/' ${FILE}`],
  ['perl -MList::Util read-only', `perl -MList::Util=first -ne 'print' ${FILE}`],
  ['perl -I include path read-only', `perl -Ilib -ne 'print' ${FILE}`],
  ['perl -0777 -ne read-only', `perl -0777 -ne 'print' ${FILE}`],
  ['sed -e with a glued script holding an i', `sed -es/a/bi/ ${FILE}`],
  ['an ambiguous-quoting read-only awk', `echo "it ; awk '{ print }' ${FILE}`],  ['sed -i.bak on a temp file', `sed -i.bak 's/a/b/' ${join(tmpdir(), 'scratch.rs')}`],
  ['awk -i inplace on a temp file', `awk -i inplace '{ print }' ${join(tmpdir(), 'scratch.rs')}`],
  ['sed -i.bak on a non-source file', `sed -i.bak 's/a/b/' build/notes.bin`],
];
for (const [name, command] of PASSES) check(`${name} writes nothing`, hit(command) === null);

console.log(`\n${passes} passed, ${fails} failed`);
process.exit(fails ? 1 : 0);
