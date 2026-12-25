// source-shell-gate-store-prose (KIT-T2179, KIT-T1618): a plain call of the bare store verbs takes quoted prose as data; a
// write beside one stays refused; a refused store call is told the route that works.
// Run: node hooks/source-shell-gate-store-prose.test.mjs

import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import { shellSourceWrites } from './lib/shell-source-write.mjs';
import { storeProseRoute } from './legacy/lib/store-prose-route.mjs';

let fails = 0;
let passes = 0;
const check = (name, cond) => {
  if (cond) { passes++; console.log(`  ok    ${name}`); } else { fails++; console.log(`  FAIL  ${name}`); }
};
const refused = (command) => shellSourceWrites(command, { shell: 'bash' }).length > 0;

const PROSE = 'the bash line has no heredoc; copy src/a.rs | tee x > y';
const PLAIN = [
  ['t notes', `t notes KIT-T1 '${PROSE}'`],
  ['t comment', `t comment KIT-T1 '${PROSE}'`],
  ['cap', `cap bug '${PROSE}' --project claude-kit`],
  ['cap with a call in double quotes', `cap bug "node code calling require('fs').cp, piped into node; ls" --project claude-kit`],
  ['braces and an asterisk', `t notes KIT-T1 '{ a * b }; copy the | rm'`],
  ['t notes from a file', 't notes KIT-T1 --file C:/scratch/note.md'],
];
for (const [name, command] of PLAIN) check(`${name} passes`, !refused(command));

const WRITES = [
  ['a redirect onto source', `t notes KIT-T1 'prose' > src/a.rs`],
  ['a substitution in double quotes', `t notes KIT-T1 "$(cp a src/a.rs)"`],
  ['a backtick in double quotes', 't notes KIT-T1 "`cp a src/a.rs`"'],
  ['a pipe into tee', `cap bug 'prose' | tee src/a.rs`],
  ['a write after the call', `t notes KIT-T1 'prose'; cp a src/a.rs`],
  ['a write chained after a script-path call', `node scripts/t.mjs notes KIT-T1 'prose' && cp a src/a.rs`],
];
for (const [name, command] of WRITES) check(`${name} stays refused`, refused(command));

const SCRIPTED = `cd /d/dev/claude-kit && node scripts/t.mjs notes KIT-T1 'when the bash line has no heredoc'`;
check('a script-path store call with prose is still refused', refused(SCRIPTED));
check('and is told the route', storeProseRoute(SCRIPTED).includes('--file'));
check('a bare verb is told it too', storeProseRoute(`t notes KIT-T1 "x"`) !== '');
check('a line with no store verb is not', storeProseRoute('cat tools/cap.txt > src/a.rs') === '' && storeProseRoute('cargo test') === '');

const HOOK = fileURLToPath(new URL('./legacy/source-shell-gate.mjs', import.meta.url));
const KIT_ROOT = fileURLToPath(new URL('..', import.meta.url));
const block = spawnSync(process.execPath, [HOOK], { cwd: KIT_ROOT, input: JSON.stringify({ session_id: 'S1', tool_name: 'Bash', tool_input: { command: SCRIPTED } }), encoding: 'utf8' });
check('the hook blocks it and prints the route', block.status === 2 && block.stderr.includes('t notes <id> --file <path>'));

console.log(`\nsource-shell-gate-store-prose: ${passes} passed, ${fails} failed`);
process.exit(fails ? 1 : 0);
