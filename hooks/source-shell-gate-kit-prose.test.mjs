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
check('control: a bare cp x src/a.rs is a write', hits('cp x src/a.rs', 'bash').some((h) => h.path === 'src/a.rs'));
check('control: Copy-Item x src/a.rs is a write', hits('Copy-Item x src/a.rs', 'powershell').some((h) => h.path === 'src/a.rs'));

console.log(`\nsource-shell-gate-kit-prose: ${passes} passed, ${fails} failed`);
process.exit(fails ? 1 : 0);
