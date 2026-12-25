#!/usr/bin/env node
// PreToolUse (AskUserQuestion|request_user_input) — every questionnaire gate in one hook run (KIT-T1451). The harness reports
// only the first refusing hook of a matcher, so seven separate gates cost one attempt per failing check; this runs them all
// (lib/question-gates-run.mjs QUESTION_GATES) and refuses ONCE with every failure, each with its fix. A gate's own exclusion
// keys, check ids and fail-open rules are unchanged: the gate scripts run as they always did. exit 2 = block, 0 = allow.
// Advisory text a gate prints (decision-gate's related decisions) is passed on as one additionalContext. Fails open on any error.
//
// A refusal saves the call as a draft file and names the one dry run of it (lib/refused-draft.mjs, KIT-T1875).
// A call that passes, whose questions match a draft that passed `q gates question --draft` with its summary, shows that
// summary to the maintainer above the dialog as a systemMessage (lib/summary-drafts.mjs, KIT-T1875), unless a text block of
// the turn already carries it: Claude Code may store the prose above the call only as a short narration copy (KIT-T1747).
// A call with no such kept summary of the brief length for its questions is refused (lib/question-summary-kept.mjs, KIT-T2034), and so is
// one whose kept summary reports on the work instead of the decision (lib/question-summary-only.mjs, KIT-D204).
// Claude Code records that message as a hook_system_message of the call, which the after-the-call audit reads
// (lib/shown-summary.mjs); the session is told in additionalContext, since a systemMessage never reaches the model.

import { excludeFooter, gitRoot, pathExcluded, readStdin } from '../lib.mjs';
import { SUMMARY_KEPT_CHECK, SUMMARY_ONLY_CHECK } from '../lib/question-checks.mjs';
import { summaryOnlyProblem } from '../lib/question-summary-only.mjs';
import { QUESTION_GATES, consolidatedBlock, runQuestionGates } from '../lib/question-gates-run.mjs';
import { keptSummaryProblem } from '../lib/question-summary-kept.mjs';
import { draftLine, saveRefusedDraft } from '../lib/refused-draft.mjs';
import { draftSummary, shownNote, summaryMessage, summaryShownAsText } from '../lib/summary-drafts.mjs';
import { turnText } from '../lib/turn-text.mjs';
import { checkFault } from '../lib/check-fault.mjs';

const SUMMARY_SLOT = '<the whole plain summary Claude writes above the call: what is decided, what each option does and costs, the recommendation>';

function shownSummary(payload, questions) {
  const summary = draftSummary(questions);
  if (!summary) return '';
  const turn = payload.transcript_path ? turnText(payload.transcript_path) : null;
  return summaryShownAsText(summary, turn?.blocks || []) ? '' : summary;
}

try {
  const raw = await readStdin();
  const payload = JSON.parse(raw || '{}');
  const questions = payload?.tool_input?.questions;
  if (!Array.isArray(questions) || !QUESTION_GATES.length) process.exit(0);
  const { blocks, context } = await runQuestionGates(payload);
  const root = gitRoot();
  const missing = !root || !pathExcluded(root, SUMMARY_KEPT_CHECK, root) ? keptSummaryProblem(questions) : '';
  if (missing) blocks.push({ gate: SUMMARY_KEPT_CHECK, text: `${missing}\n${excludeFooter(SUMMARY_KEPT_CHECK)}` });
  const offTopic = !root || !pathExcluded(root, SUMMARY_ONLY_CHECK, root) ? summaryOnlyProblem(draftSummary(questions)) : '';
  if (offTopic) blocks.push({ gate: SUMMARY_ONLY_CHECK, text: `${offTopic}\n${excludeFooter(SUMMARY_ONLY_CHECK)}` });
  if (blocks.length) {
    const file = saveRefusedDraft('question', { summary: draftSummary(questions) || SUMMARY_SLOT, questions }, payload.tool_use_id);
    process.stderr.write(consolidatedBlock(blocks, { resendLine: draftLine('question', file) }));
    process.exit(2);
  }
  const summary = shownSummary(payload, questions);
  const notes = [...(summary ? [shownNote(summary)] : []), ...context];
  const out = {
    ...(summary ? { systemMessage: summaryMessage(summary) } : {}),
    ...(notes.length ? { hookSpecificOutput: { hookEventName: 'PreToolUse', additionalContext: notes.join('\n\n') } } : {}),
  };
  if (Object.keys(out).length) process.stdout.write(JSON.stringify(out));
} catch (e) {
  checkFault('question-gates', 'orchestrate', e);
}
process.exit(0);
