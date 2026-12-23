// source-shell-gate-own-q (KIT-T2181): a plain call of the kit's own q script by path takes its quoted pattern as data;
// another script of that name, a redirect, a substitution or a later write stays refused.
// Run: node hooks/source-shell-gate-own-q.test.mjs

import { tmpdir } from 'node:os';
import { fileURLToPath } from 'node:url';
import { shellSourceWrites } from './lib/shell-source-write.mjs';

let fails = 0;
let passes = 0;
const check = (name, cond) => {
  if (cond) { passes++; console.log(`  ok    ${name}`); } else { fails++; console.log(`  FAIL  ${name}`); }
};
const KIT = fileURLToPath(new URL('..', import.meta.url)).replace(/\\/g, '/').replace(/\/$/, '');
const refused = (command) => shellSourceWrites(command, { shell: 'bash' }).length > 0;
const P = '"another part of the same command may write, copy or move"';

for (const [name, command] of [
  ['after a cd, piped into cut', `cd ${KIT} && node scripts/q.mjs code ${P} --dir "C:/x/agent.jsonl" -B 1 2>&1 | cut -c1-1500`],
  ['by absolute path', `node ${KIT}/scripts/q.mjs code ${P}`],
]) check(`${name} passes`, !refused(command));

for (const [name, command] of [
  ['another folder\'s q script', `cd ${tmpdir().replace(/\\/g, '/')} && node scripts/q.mjs code ${P}`],
  ['a redirect onto source', `node ${KIT}/scripts/q.mjs code x > src/a.rs`],
  ['a redirect beside the pattern', `node ${KIT}/scripts/q.mjs code ${P} > out.txt`],
  ['a substitution in the pattern', `node ${KIT}/scripts/q.mjs code "$(cp a src/a.rs)"`],
  ['a write after the call', `node ${KIT}/scripts/q.mjs code x && cp a src/a.rs`],
  ['a redirect behind mixed quotes', `node ${KIT}/scripts/q.mjs code "it's" > src/a.rs 'x'`],
  ['a substitution behind mixed quotes', `node ${KIT}/scripts/q.mjs code "it's $(cp a src/a.rs)" 'x'`],
  ['a preloaded module', `node -r ./x.cjs ${KIT}/scripts/q.mjs code ${P}`],
]) check(`${name} stays refused`, refused(command));

console.log(`\nsource-shell-gate-own-q: ${passes} passed, ${fails} failed`);
process.exit(fails ? 1 : 0);
