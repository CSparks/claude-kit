// dispatch-owed-edit (KIT-T2192): a brief that leaves a file to another session and asks for text meant for it is warned,
// in the dispatch and its dry run; either half alone is not.
// Run: node hooks/dispatch-owed-edit.test.mjs

import { fileURLToPath } from 'node:url';
import { owedEditWarning } from './dispatch-owed-edit.mjs';
import { runAgentGates } from './lib/agent-gates-run.mjs';

let fails = 0;
let passes = 0;
const check = (name, cond) => {
  if (cond) { passes++; console.log(`  ok    ${name}`); } else { fails++; console.log(`  FAIL  ${name}`); }
};
const BRIEF = 'Do not edit docs/licenses.md: the project file reserves it for another session. Draft the ledger rows in results/notes.md.';

const warned = owedEditWarning(BRIEF);
check('the two halves together are warned', warned.includes('open ticket') && warned.includes('ListAgents') && warned.includes('Chris'));
check('the owner said first is warned too', owedEditWarning('Another session owns docs/licenses.md. Write the entries in your report.') !== '');
check('a file left to another session with no text asked is not', owedEditWarning('Another session owns rust/pits-coder. Do not edit it. Report in five lines.') === '');
check('rows asked with no other session is not', owedEditWarning('Draft the ledger rows and add them to docs/licenses.md.') === '');
check('a brief with neither is not judged', owedEditWarning('cargo check the codec crate') === '');

const cwd = fileURLToPath(new URL('..', import.meta.url));
const run = await runAgentGates({ input: { description: '[Sonnet 5.6] probe', prompt: BRIEF, model: 'sonnet', subagent_type: 'claude-kit:implementer' }, cwd });
check('the dry run shows the warning', [...run.blocks, ...run.notes].some((n) => n.text.includes('KIT-T2192')));
check('and no refusal is made for it', !run.blocks.some((b) => /^BLOCKED:[^\n]*KIT-T2192/m.test(b.text)));

console.log(`\ndispatch-owed-edit: ${passes} passed, ${fails} failed`);
process.exit(fails ? 1 : 0);
