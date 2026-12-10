// prose-ask-rewording — for each phrase the prose-ask gate matched, a wording that passes when the sentence only describes
// and nothing waits on the maintainer (KIT-T1883). It names who acts (an agent, its report, Claude) instead of addressing him,
// so a future-tense description of a report or the next step no longer reads as a wait. When something does wait on him,
// the refusal's rule stands: the questionnaire, never a rewording. Every example passes lib/prose-ask.mjs (the test proves it).
//
//   REWORDINGS                -> [{ kind, test, example }] in match order
//   rewordingFor(phrase)      -> the first entry whose test matches the phrase, else the fallback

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
