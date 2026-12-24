#!/usr/bin/env node
// PreToolUse (AskUserQuestion|request_user_input) — the dialog makes sense alone (KIT-D182, KIT-T1741). The maintainer may see
// only the question dialog while it is open, so each question line names what is being decided and each option description
// says what it does on a concrete example (lib/question-standalone.mjs). The summary block still goes above the call, never
// inside it (KIT-D173). exit 2 = block. Check id: question-standalone. Runs through question-gates.mjs and the dry run
// (q gates question --draft). Fails open on any error.

import { payload, gitRoot, adopted, pathExcluded, excludeFooter } from './lib.mjs';
import { STANDALONE_RULE, standaloneProblems } from './lib/question-standalone.mjs';
import { STANDALONE_CHECK as CHECK_ID } from './lib/question-checks.mjs';
import { checkFault } from './lib/check-fault.mjs';

const TOOLS = new Set(['AskUserQuestion', 'request_user_input']);

function blockMessage(problems) {
  return [
    'BLOCKED: the questionnaire does not make sense on its own (KIT-D182, KIT-T1741). The maintainer may see only the dialog while it is open.',
    ...problems.map((p) => `  "${p.header}" ${p.where}: ${p.why}`),
    '',
    `Rule: ${STANDALONE_RULE}.`,
    'Fix: write the question line as what is being decided ("What does Save as ensemble store: only the tracks Chris selects, or every track',
    'with a role?"), and give each option what it does on a real example ("Saves only the tracks Chris picks, for example bass and drums as',
    'a rhythm section"). Keep the summary block above the call as reply text, never inside the questionnaire (KIT-D173).',
    'Dry run: q gates question --draft <file.json>.',
    '',
    excludeFooter(CHECK_ID),
  ].join('\n');
}

try {
  const p = await payload();
  if (p.tool_name && !TOOLS.has(p.tool_name)) process.exit(0);
  const questions = p.tool_input?.questions;
  const root = gitRoot();
  if (!Array.isArray(questions) || !questions.length || !adopted(root) || pathExcluded(root, CHECK_ID, root)) process.exit(0);
  const problems = standaloneProblems(questions);
  if (problems.length) {
    process.stderr.write(blockMessage(problems));
    process.exit(2);
  }
} catch (e) {
  checkFault('question-standalone-gate', CHECK_ID, e);
}
process.exit(0);
