// prose-ask-rewording — for each phrase the prose-ask gate matched, a wording that passes when the sentence only describes
// and nothing waits on the maintainer (KIT-T1883). It names who acts (an agent, its report, Claude) instead of addressing him,
// so a future-tense description of a report or the next step no longer reads as a wait. When something does wait on him,
// the refusal's rule stands: the questionnaire, never a rewording. Every example passes lib/prose-ask.mjs (the test proves it).
//
//   REWORDINGS                -> [{ kind, test, example }] in match order
//   rewordingFor(phrase)      -> the first entry whose test matches the phrase, else the fallback
//   rewriteSentence(sentence, phrase) -> the sentence itself with a hand-back phrase swapped for "report", else null
//   CONCRETE_LEAD             -> the line that introduces that sentence in the refusal

import { proseAskMatches } from './prose-ask.mjs';

const REPORT = {
  kind: 'a decision or input a report will carry',
  test: /\bneeds?\b|\bpending\b|\bfrom (?:you|chris)\b|\bapproval\b|\bgo-ahead\b|\bsign-?off\b/i,
  example: 'The planner lists any open questions in its report; each one goes into a questionnaire when it comes back.',
};
const NEXT_STEP = {
  kind: 'an offer or a question about the next step',
  test: /\bwant me to\b|\bdo you want\b|\bshould I\b|\bshall I\b|\bwould you like me to\b|\bif you\b|\bI (?:can|could|will|would|'ll)\b/i,
  example: 'Claude runs the next step now and reports the result.',
};
const HAND_BACK = {
  kind: 'a hand-back asking to be told',
  test: /\blet me know\b|\btell me\b|\bsay the word\b|\bsay so\b|\bjust\b|\bsimply\b|\bonce you\b/i,
  example: 'The reviewer flags anything that looks wrong in its report.',
};
const CHOICE = {
  kind: 'a choice left with the maintainer',
  test: /\bcalls?\b|\bup to\b|\byours to\b|\bfor (?:you|chris) to\b|\bopen for\b|\bwhich\b|\bwaiting\b|\bawaiting\b/i,
  example: 'The choice goes into a questionnaire this turn; the rest of the work runs on.',
};
const FALLBACK = {
  kind: 'a request',
  test: /./,
  example: 'Claude does the next step and reports it; anything only the maintainer can decide goes into a questionnaire.',
};

export const REWORDINGS = [CHOICE, REPORT, NEXT_STEP, HAND_BACK, FALLBACK];

export const rewordingFor = (phrase) => REWORDINGS.find((r) => r.test.test(String(phrase || ''))) || FALLBACK;

// A hand-back phrase swaps for a verb the writer of the sentence can keep: "commit them or tell me what they want" becomes
// "commit them or report what they want". The swap is offered only when the whole reworded sentence passes the matcher.
const SWAPS = [/^tell me$/i, /^let me know$/i];
const SWAP_VERB = 'report';
export const CONCRETE_LEAD = 'This sentence with the phrase swapped for a verb that names who acts (use it only when nothing waits on him):';

const capitalised = (word) => word.charAt(0).toUpperCase() + word.slice(1);

/** The sentence with its matched phrase swapped, or null when the phrase has no swap or the result still matches. */
export function rewriteSentence(sentence, phrase) {
  const text = String(sentence || '');
  const found = String(phrase || '');
  if (!SWAPS.some((swap) => swap.test(found))) return null;
  const at = text.toLowerCase().indexOf(found.toLowerCase());
  if (at < 0) return null;
  const verb = /^[A-Z]/.test(found) ? capitalised(SWAP_VERB) : SWAP_VERB;
  const reworded = `${text.slice(0, at)}${verb}${text.slice(at + found.length)}`;
  return proseAskMatches(reworded).length === 0 ? reworded : null;
}
