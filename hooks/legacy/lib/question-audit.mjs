// question-audit — the after-the-call check of the summary above a questionnaire (KIT-D153, KIT-D152). Claude Code
// writes a reply to the transcript after the PreToolUse hooks run, so a same-reply summary is unreadable before the
// call; once the call has run it is on disk. The audit judges that a plain summary of reasonable length stands DIRECTLY
// above the call (KIT-T1448): the text and narration between the last tool call or answer and this call, in the same
// reply. Text above an earlier tool call, or above an earlier questionnaire's answer, does not count; a re-ask needs its
// own summary, and so does a resend after a hook refused the call (KIT-T1465). The question fields never count and never carry the summary (RDG-D145).
// A summary stored only as a narration copy fails at any length (KIT-D182) unless the dialog stands alone (question-standalone
// passes) and the copy is not empty: then the audit passes it and the bundle and term checks are skipped (narrationAccepted).
// A failing audit is a process failure the hook files. The writer does not choose that form (KIT-T1747), so its remedy is a
// restatement in the turn's closing reply, which Claude Code stores whole. A summary the PreToolUse hook itself showed the maintainer for this call (a kept dry-run summary,
// recorded as a hook_system_message, lib/shown-summary.mjs) of at least the brief length passes; prose the session wrote
// is judged by the rule above, unchanged (KIT-T1875).
//
//   auditQuestionnaire(file, call) -> null when the call cannot be audited yet (no questions, or its entry is not in
//                                     the transcript); else { problems, turn, words } where problems is [] for a sound
//                                     summary and words is the count judged; shownByHook is true when the hook-shown summary passed it
//   narrationOnly(turn) -> true when every block counted above the call is a narration copy
//   auditMessage(audits, filingNote?) -> the text sent to the model for the thin summaries in `audits`
//                                     ([{ call, audit }] with a non-empty audit.problems), ending with the filing note

import { BRIEF_RULE, briefProblems, wordCount } from '../../lib/question-brief.mjs';
import { turnText } from '../../lib/turn-text.mjs';
import { hookShownSummary } from './shown-summary.mjs';
import { BRIEF_CHECK } from '../../lib/question-checks.mjs';
import { excludeFooter } from '../../lib/exclusions.mjs';
import { standaloneProblems } from '../../lib/question-standalone.mjs';

const BLOCK_CHARS = 400;

export const narrationOnly = (turn) => turn.blocks.length > 0 && turn.blocks.every((b) => b.kind === 'narration');

export function auditQuestionnaire(file, call) {
  const questions = call?.input?.questions;
  if (!call?.id || !Array.isArray(questions) || !questions.length) return null;
  const turn = turnText(file, { beforeToolUseId: call.id, adjacent: true });
  if (!turn) return null;
  const shown = hookShownSummary(file, call.id);
  if (shown && !briefProblems(shown).length) return { problems: [], turn: { ...turn, prose: shown }, words: wordCount(shown), shownByHook: true };
  const words = wordCount(turn.prose);
  if (narrationOnly(turn) && words > 0 && !standaloneProblems(questions).length) return { problems: [], turn, words, narrationAccepted: true };
  return { problems: briefProblems(turn.prose, { narrationOnly: narrationOnly(turn) }), turn, words };
}

const lines = (problems) => problems.map((p) => `  - ${p.part}: ${p.wanted}`);
const blocksRead = (turn) => turn.blocks.map((b) => `    [${b.kind}, ${wordCount(b.text)} words] "${b.text.replace(/\s+/g, ' ').slice(0, BLOCK_CHARS)}"`);
const NARRATION_NOTE = '  Only narration blocks were recorded above the call: Claude Code stored the prose written above it as a short rewrite, and the maintainer saw only that copy. The writer does not choose this form: prose written as reply text above a tool call can be stored as a narration rewrite (KIT-T1747), and the copy cannot be told apart from a status line, so a narration-only summary fails at any length (KIT-D182).';
const REPLY_REMEDY = `Write the summary now, in the same message as the call and directly above it (${BRIEF_RULE}), then re-ask (or tell him what changed) so the answer rests on it. A re-ask, and a resend after a block, needs its own whole summary (KIT-T1465).`;
const NARRATION_REMEDY = 'Restate the whole summary (what was decided, what each option did and cost, the recommendation, his answer) in the closing reply of this turn, a message with no tool call: Claude Code stores a closing reply whole. Say there whether his answer still holds; if it may not, re-ask after it. Next time prevent it: put the summary in the draft and run q gates question --draft <file.json> before the call; a pass is shown to him above the dialog when the call carries the same questions (KIT-T1875).';

function oneAudit({ call, audit }) {
  const header = call.input.questions.map((q) => q?.header || q?.question).filter(Boolean).join(' / ');
  const read = blocksRead(audit.turn);
  const count = `${audit.turn.blocks.length} block${audit.turn.blocks.length === 1 ? '' : 's'}`;
  return [
    `Questionnaire "${header}": the summary above it is missing, too short, or stored only as a narration copy`,
    ...lines(audit.problems),
    `  Counted ${audit.words} words in ${count}: every text and narration block directly above the call, back to the previous tool call or answer (nothing above that counts).${read.length ? ' Blocks counted, oldest first:' : ''}`,
    ...read,
    ...(narrationOnly(audit.turn) ? [NARRATION_NOTE] : []),
  ].join('\n');
}

export function auditMessage(audits, filingNote = '') {
  return [
    'PROCESS FAILURE. Question-brief audit (KIT-D153, KIT-D182): the questionnaire already reached the maintainer without a plain summary above it.',
    ...audits.map(oneAudit),
    audits.every((a) => narrationOnly(a.audit.turn)) ? NARRATION_REMEDY : REPLY_REMEDY,
    ...(filingNote ? [filingNote] : []),
    excludeFooter(BRIEF_CHECK),
  ].join('\n');
}
