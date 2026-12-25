// Shared by the questionnaire gate tests: does a gate run for AskUserQuestion, on its own or through the one orchestrator that
// runs every questionnaire gate (question-gates.mjs, KIT-T1451).
//   questionGateWired(script) -> boolean   script: 'decision-gate' or 'decision-gate.mjs'

import { QUESTION_GATES } from './lib/question-gates-run.mjs';
import { WIRING_TABLE } from './wiring-table.mjs';

export function questionGateWired(script) {
  const name = script.endsWith('.mjs') ? script : `${script}.mjs`;
  return WIRING_TABLE.some((w) => w.event === 'PreToolUse' && /AskUserQuestion/.test(w.matcher)
    && (w.script === name || (w.script === 'question-gates.mjs' && QUESTION_GATES.includes(name))));
}
