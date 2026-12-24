// source-shell-gate-test-pattern (KIT-T2234): a word such as `copy` inside the quoted pattern of `node --test-name-pattern` is
// part of a regular expression, not a copy. A real copy onto a source path, a substitution in the pattern, a script's own
// argument and a redirect stay refused.
// Run: node hooks/source-shell-gate-test-pattern.test.mjs

import { shellSourceWrites } from './lib/shell-source-write.mjs';

let fails = 0;
let passes = 0;
const check = (name, cond, detail = '') => {
  if (cond) { passes++; console.log(`  ok    ${name}`); } else { fails++; console.log(`  FAIL  ${name} ${detail}`); }
};
const SHELLS = ['bash', 'powershell'];
const each = (verdict, name, command, expected) => {
  for (const shell of SHELLS) {
    const hits = shellSourceWrites(command, { shell });
    check(`${shell} ${verdict}: ${name}`, (hits.length > 0) === expected, expected ? command : JSON.stringify(hits));
  }
};
const passed = (name, command) => each('passes', name, command, false);
const refused = (name, command) => each('refused', name, command, true);

passed('the smallest refused form', 'node --test-name-pattern="copy runner" a.mjs');
passed('an alternation with the flag apart', 'node --test --test-name-pattern "a|copy runner|c" a.test.mjs | head -3');
passed('the reported call', 'cd x && node --test --test-name-pattern="every form|cargo config puts|copy runner|deprecation" scripts/a.test.mjs 2>&1 | head -30');
passed('behind timeout, single-quoted, the skip pattern', "timeout 170 node --test --test-skip-pattern='rm src/a.rs' a.test.mjs");

refused('a copy onto a source file', 'cp a.txt src/a.rs');
refused('a copy after the test call', 'node --test --test-name-pattern="copy runner" a.test.mjs && cp a.txt src/a.rs');
refused('a redirect of the test call into a source file', 'node --test --test-name-pattern="copy runner" a.test.mjs > src/a.rs');
refused('a substitution in the pattern', 'node --test --test-name-pattern="$(cp a.txt src/a.rs)" a.test.mjs');
refused('the pattern as a script argument', 'node tool.mjs --test-name-pattern="cp a.txt src/a.rs"');
refused('another node option holding the words', 'node --title="cp a.txt src/a.rs" a.mjs');
refused('another program given the flag', 'runner --test-name-pattern="cp a.txt src/a.rs"');

console.log(`\nsource-shell-gate-test-pattern: ${passes} passed, ${fails} failed`);
process.exit(fails ? 1 : 0);
