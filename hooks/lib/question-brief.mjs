// question-brief.mjs — the standard for the summary above a questionnaire (KIT-D153): a plain summary of reasonable
// length, written as reply text, came first. Its wording is free; its presence, length and stored form are judged.
//
//   briefProblems(prose, { narrationOnly }) -> [{ part: 'summary', wanted }] when the prose is shorter than BRIEF_MIN_WORDS,
//                        or when the transcript holds only a narration copy above the call (narrationOnly); [] otherwise
//   BRIEF_RULE           -> the rule as one line, for a message and `q gates question`
//   BRIEF_MIN_WORDS      -> the shortest summary that passes
//   wordCount(text)      -> the words in a text

export const BRIEF_MIN_WORDS = 40;
export const BRIEF_RULE = `a plain summary first, as reply text in the same message as the call and directly above it (what is being decided, what each option does and costs, your recommendation), at least ${BRIEF_MIN_WORDS} words, then the questionnaire, whose questions never carry the summary; a re-ask needs its own`;

export const wordCount = (text) => String(text || '').split(/\s+/).filter(Boolean).length;

// Claude Code may store the prose above a tool call as a short narration rewrite, whatever the writer meant (KIT-T1747);
// the maintainer sees only that copy, and it cannot be told apart from a status line, so it fails at any length (KIT-D182).
export function briefProblems(prose, { narrationOnly = false } = {}) {
  const words = wordCount(prose);
  if (narrationOnly) return [{ part: 'summary', wanted: `${BRIEF_RULE}; only a short narration copy stands above the call (${words} words as stored), and that copy is all the maintainer saw` }];
  return words >= BRIEF_MIN_WORDS ? [] : [{ part: 'summary', wanted: `${BRIEF_RULE}; the text counted before the call has ${words} words` }];
}
