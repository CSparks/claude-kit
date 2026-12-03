// question-brief.mjs — the standard for the summary above a questionnaire (KIT-D153): a plain summary of reasonable
// length, written as reply text, came first. Its wording is free; its presence, length and channel are judged.
//
//   briefProblems(prose, { narrationOnly }) -> [{ part: 'summary', wanted }] when the prose is shorter than BRIEF_MIN_WORDS,
//                        or when the transcript holds only commentary above the call (narrationOnly); [] otherwise
//   BRIEF_RULE           -> the rule as one line, for a message and `q gates question`
//   BRIEF_MIN_WORDS      -> the shortest summary that passes
//   wordCount(text)      -> the words in a text

export const BRIEF_MIN_WORDS = 40;
export const BRIEF_RULE = `a plain summary first, as reply text (not commentary) in the same message as the call and directly above it (what is being decided, what each option does and costs, your recommendation), at least ${BRIEF_MIN_WORDS} words, then the questionnaire, whose questions never carry the summary; a re-ask needs its own`;

export const wordCount = (text) => String(text || '').split(/\s+/).filter(Boolean).length;

// Commentary written beside a tool call reaches the maintainer as a shortened copy, or not at all while the dialog is open,
// so a summary the transcript holds only as commentary fails at any length (KIT-D182).
export function briefProblems(prose, { narrationOnly = false } = {}) {
  const words = wordCount(prose);
  if (narrationOnly) return [{ part: 'summary', wanted: `${BRIEF_RULE}; only commentary stands above the call (${words} words as stored), and commentary is not a summary the maintainer reliably sees` }];
  return words >= BRIEF_MIN_WORDS ? [] : [{ part: 'summary', wanted: `${BRIEF_RULE}; the text counted before the call has ${words} words` }];
}
