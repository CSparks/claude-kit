// source-shell-gate-kit-prose (KIT-T1692): the quoted prose arguments of a kit verb (`t new feature "<title>" --description "<prose>"`)
// are data, never a file operation: the English word "copy" followed by a slash-bearing word is no `cp` into source.
// Run: node hooks/source-shell-gate-kit-prose.test.mjs

import { shellSourceWrites } from './lib/shell-source-write.mjs';

let fails = 0;
let passes = 0;
const check = (name, cond) => {
  if (cond) { passes++; console.log(`  ok    ${name}`); } else { fails++; console.log(`  FAIL  ${name}`); }
};
const hits = (command, shell) => shellSourceWrites(command, { shell });

const PROSE = 'Import the catalog: sizes, prices, copy and webp images from data/skini-inc-export, and wire it to app/shop/page.tsx and/any.rs';
const feature = (title) => `t new feature "${title}" --description "${PROSE}"`;
const THREE = [feature('Catalog import'), feature('Shop pages'), feature('Checkout flow')];

for (const shell of ['powershell', 'bash']) {
  check(`${shell}: three t new feature commands joined by newlines are no write`, hits(THREE.join('\n'), shell).length === 0);
  check(`${shell}: three t new feature commands joined by semicolons are no write`, hits(THREE.join('; '), shell).length === 0);
  check(`${shell}: one t new feature with a copy sentence is no write`, hits(THREE[0], shell).length === 0);
  check(`${shell}: cap with a copy sentence is no write`, hits(`cap bug "copy and webp images into a/b.rs" --project x`, shell).length === 0);
  check(`${shell}: control: a real cp into source after the kit calls is still a write`, hits(`${THREE[0]}\ncp x src/a.rs`, shell).some((h) => /src\/a\.rs/.test(h.path)));
}
const SENTENCE = 'sizes, prices, copy and webp images from data/export into app/shop';
const call = (title) => `t new feature "${title}" --description "${SENTENCE}"`;
const ps = (command) => hits(command, 'powershell');
const writes = (command, path) => ps(command).some((h) => h.path === path);

check('powershell: a feature call inside a foreach block is no write', ps(`foreach ($x in 1..3) { ${call('A')} }`).length === 0);
check('powershell: a feature call inside a try block is no write', ps(`try { ${call('A')} } catch { }`).length === 0);
check('powershell: a feature call in a subexpression is no write', ps(`$id = (${call('A')})`).length === 0);
check('powershell: a feature call assigned to a variable is no write', ps(`$out = ${call('A')}`).length === 0);
check('powershell: three assigned feature calls are no write', ps(THREE.map((c) => `$r = ${c}`).join('\n')).length === 0);
check('powershell: a prose string stored in a variable is no write', ps(`$d = "${SENTENCE}"\n${call('A')}`).length === 0);
check('powershell: a prose here-string stored in a variable is no write', ps(`$d = @'\n${SENTENCE}\n'@\nt new feature "A" --description $d`).length === 0);
check('bash: a feature call in a substitution is no write', hits(`id=$(${call('A')})`, 'bash').length === 0);
check('control: a cp in the else branch after a kit call in braces is still a write', writes(`if ($x) { ${call('A')} } else { cp x src/a.rs }`, 'src/a.rs'));
check('control: a cp in the head before a kit call in braces is still a write', writes(`foreach ($x in 1) { cp x src/a.rs; ${call('A')} }`, 'src/a.rs'));
check('control: a redirect after a kit call in braces is still a write', writes(`foreach ($x in 1) { ${call('A')} > src/a.rs }`, 'src/a.rs'));
check('control: a string assignment joined to a cp by plus is still judged', ps('$d = "a" + (Copy-Item x src/a.rs)').length > 0);
check('control: a string assignment with a subexpression is still judged', ps('$d = "$(Copy-Item x src/a.rs)"').length > 0);
check('control: a copy after the assigned kit call on the same line is still a write', writes(`$r = ${call('A')}; Copy-Item x src/a.rs`, 'src/a.rs'));
const bashWrites = (command, path) => hits(command, 'bash').some((h) => h.path === path);
check('bypass: bash `cp = "src/a.rs"` is a copy, not an assignment', bashWrites('cp = "src/a.rs"', 'src/a.rs'));
check('bypass: bash `mv = \'src/a.rs\'` is a move, not an assignment', bashWrites("mv = 'src/a.rs'", 'src/a.rs'));
check('bypass: bash `install = "src/a.rs"` is no assignment', bashWrites('install = "src/a.rs"', 'src/a.rs'));
check('bypass: powershell `Set-Content = "src/a.rs"` has no $variable on the left', writes('Set-Content = "src/a.rs"', 'src/a.rs'));
check('bypass: powershell a bare word before = is no assignment', writes('Out-File = "src/a.rs"', 'src/a.rs'));
check('bypass: bash tee operand after `= t q` is no kit call position', bashWrites('tee y = t q "src/a.rs"', 'src/a.rs'));
check('bypass: powershell Set-Content with a parenthesised kit call as its path is judged whole', writes('Set-Content (t q "src/a.rs") v', 'src/a.rs'));
check('bypass: powershell a braced kit call after a write tool inside try is judged whole', writes('try { Set-Content { t q "src/a.rs" } }', 'src/a.rs'));
check('bypass: powershell a write tool and its operand split by a kit call are judged whole', writes('if ($x) { Out-File t q "src/a.rs" }', 'src/a.rs'));
check('bypass: bash a substitution nested in a kit call quote is judged', hits('r=$(t note "$(cp x src/a.rs)")', 'bash').length > 0);
check('bypass: bash a backtick substitution nested in a kit call quote is judged', hits('r=$(t note "`cp x src/a.rs`")', 'bash').length > 0);
check('bypass: powershell a subexpression nested in an assigned kit call quote is judged', ps('$r = t note "$(Copy-Item x src/a.rs)"').length > 0);
check('bypass: powershell a nested subexpression in a block kit call is judged', ps('foreach ($x in 1) { t note "$(Copy-Item x src/a.rs)" }').length > 0);
check('bypass: bash `FOO=t cp x "src/a.rs"` is an env prefix, not a kit call', bashWrites('FOO=t cp x "src/a.rs"', 'src/a.rs'));
check('bypass: bash `FOO=q mv x "src/a.rs"` is an env prefix, not a kit call', bashWrites('FOO=q mv x "src/a.rs"', 'src/a.rs'));
check('bypass: bash a command substitution after the kit call is judged', hits('r=$(t q "a" $(cp x "src/a.rs"))', 'bash').length > 0);
check('bypass: bash a backtick substitution after the kit call is judged', hits('r=$(t q "a" `cp x "src/a.rs"`)', 'bash').length > 0);
check('bypass: powershell a braced block after the kit call is judged', writes('foreach ($x in 1) { t q "a" { Set-Content "src/a.rs" v } }', 'src/a.rs'));
check('bypass: powershell a parenthesised command after the kit call is judged', ps('$r = t q "a" (Copy-Item x "src/a.rs")').length > 0);
check('bypass: bash env prefix then a kit-named argument is no kit call: `r=$(cp q "src/a.rs")`', hits('r=$(cp q "src/a.rs")', 'bash').length > 0);
check('bypass: powershell a write tool word among the kit call arguments is judged', writes('$r = t q Set-Content "src/a.rs"', 'src/a.rs'));
check('bypass: bash a write tool word among the kit call arguments is judged', bashWrites('r=$(t q tee "src/a.rs")', 'src/a.rs'));
check('bypass: powershell a quoted redirect target after an assigned kit call is judged', writes('$r = t q "a" > "src/a.rs"', 'src/a.rs'));
check('bypass: powershell a quoted redirect target after a block kit call is judged', writes('foreach ($x in 1) { t q "a" > "src/a.rs" }', 'src/a.rs'));
check('bypass: bash a quoted redirect target after a substitution kit call is judged', bashWrites('r=$(t q "a" > "src/a.rs")', 'src/a.rs'));
check('bypass: astral characters in a masked span do not shift the mask onto the command', writes(`foreach ($x in 1) { t q "${'\u{1F600}'.repeat(16)}" } else { Out-File "src/a.rs" }`, 'src/a.rs'));
check('control: a redirect to null after an assigned feature call is no write', ps(`$r = ${call('A')} > $null`).length === 0);
check('control: an emoji in the prose of an assigned feature call is no write', ps(`$r = t new feature "${'\u{1F600}'} ${SENTENCE}"`).length === 0);
check('control: a bare cp x src/a.rs is a write', hits('cp x src/a.rs', 'bash').some((h) => h.path === 'src/a.rs'));
check('control: Copy-Item x src/a.rs is a write', hits('Copy-Item x src/a.rs', 'powershell').some((h) => h.path === 'src/a.rs'));

console.log(`\nsource-shell-gate-kit-prose: ${passes} passed, ${fails} failed`);
process.exit(fails ? 1 : 0);
