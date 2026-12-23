// dispatch-writer-env (KIT-T2180): a brief naming the wrong build-writer variable is warned, in the dispatch and its dry
// run; the right name is not; a brief naming neither is not judged.
// Run: node hooks/dispatch-writer-env.test.mjs

import { fileURLToPath } from 'node:url';
import { writerEnvWarning } from './dispatch-writer-env.mjs';
import { runAgentGates } from './lib/agent-gates-run.mjs';

let fails = 0;
let passes = 0;
const check = (name, cond) => {
  if (cond) { passes++; console.log(`  ok    ${name}`); } else { fails++; console.log(`  FAIL  ${name}`); }
};

const RIGHT = 'CLAUDE_KIT_BUILD_WRITER';
const WRONG = 'Build with CLAUDE_BUILD_WRITER=codec set.';
const warned = writerEnvWarning(WRONG);
check('the wrong name is warned about', warned.includes('CLAUDE_BUILD_WRITER'));
check('the right form is printed', warned.includes(`export ${RIGHT}=`) && warned.includes(`$env:${RIGHT}`));
check('a bare BUILD_WRITER is warned about', writerEnvWarning('set BUILD_WRITER=x') !== '');
check('the right name is not', writerEnvWarning(`export ${RIGHT}='s|a'; cargo check`) === '');
check('a brief naming neither is not judged', writerEnvWarning('cargo check the codec crate; builds --wait if held') === '');
check('the right name beside the wrong one still warns', writerEnvWarning(`${RIGHT} and CLAUDE_BUILD_WRITER`) !== '');

const cwd = fileURLToPath(new URL('..', import.meta.url));
const run = await runAgentGates({ input: { description: '[Sonnet 5.6] probe', prompt: WRONG, model: 'sonnet', subagent_type: 'claude-kit:implementer' }, cwd });
const all = [...run.blocks, ...run.notes];
check('the dry run shows the warning', all.some((n) => n.text.includes(`export ${RIGHT}=`)));

console.log(`\ndispatch-writer-env: ${passes} passed, ${fails} failed`);
process.exit(fails ? 1 : 0);
