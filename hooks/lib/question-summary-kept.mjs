// question-summary-kept — a questionnaire is refused unless its plain summary was kept by a dry run (KIT-T2034). The summary Chris
// sees above the dialog is the one the hook shows from the kept dry-run draft (lib/summary-drafts.mjs); prose written above the call
// may be stored only as a short narration copy he never reads in full (KIT-T1747), so a call with no kept summary of the brief
// length for these same questions is refused, with the one fix: put the summary in the draft and dry-run it.
//
//   KEPT_SUMMARY_FIX                       -> the fix line
//   keptSummaryProblem(questions, kept?)   -> the refusal text, or '' when a kept summary of BRIEF_MIN_WORDS or more words exists
//                                             (or no private folder exists to keep one in); `kept` defaults to the kept draft summary

import { BRIEF_MIN_WORDS, wordCount } from './question-brief.mjs';
import { draftSummary, summaryStoreAvailable } from './summary-drafts.mjs';

export const KEPT_SUMMARY_FIX = `add a "summary" field to the draft (at least ${BRIEF_MIN_WORDS} words: what is decided, what each option does and costs, your recommendation) and dry-run it with q gates question --draft <file.json> until it prints PASS; send the call with exactly the same questions`;

export function keptSummaryProblem(questions, kept = draftSummary(questions)) {
  if (!questions?.length || !summaryStoreAvailable()) return '';
  const words = wordCount(kept);
  if (words >= BRIEF_MIN_WORDS) return '';
  const have = words ? `the kept summary for these questions has ${words} words` : 'no dry-run summary is kept for these questions';
  return `${have}, and the plain summary must reach Chris with the call: prose written above a call can be stored as a short narration copy, so only a kept dry-run summary is certain to be shown above the dialog (KIT-T2034).\nFix: ${KEPT_SUMMARY_FIX}.`;
}
