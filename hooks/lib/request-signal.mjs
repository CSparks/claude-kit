// request-signal — which capture signal, if any, makes a maintainer message an actionable request (request-gate.mjs).
// A signal whose match is only a time phrase ("at some point", "eventually", "in the future", "down the road") is
// storytelling or design description ("there was a kink in the plan at some point") unless a sentence holding it
// also asks: a wish or a plea (let's, I'd, I want, I need, please), "we" or "you" with a modal (we should, could you)
// or a need stated (needs, should, has to). A second-person story line ("eventually you find the wreck") does not
// ask. Holds for the built-in signals and for a project's own `capture.signals` list alike.
//
//   requestSignal(signals, text) -> the first signal (RegExp) that counts, or undefined

const TIME_ONLY = /^(?:at some point|eventually|in the future|down the (?:road|line))$/i;
const MODAL = "(?:should|could|can|need(?:s)?|must|have to|ought|want|may|might|would)";
const ASK_CUE = new RegExp([
  "\\b(?:let'?s|i'?d|i want|i need|please|gotta)\\b",
  `\\b(?:we|you)\\s+${MODAL}\\b`,
  `\\b${MODAL}\\s+(?:we|you)\\b`,
  "\\b(?:needs?|should|has to|have to)\\b",
].join('|'), 'i');

const sentencesOf = (text) => text.split(/(?<=[.!?])\s+|\n+/).filter(Boolean);

function counts(re, text) {
  const m = re.exec(text);
  if (!m) return false;
  if (!TIME_ONLY.test(m[0].trim())) return true;
  return sentencesOf(text).some((s) => re.test(s) && ASK_CUE.test(s));
}

export const requestSignal = (signals, text) => signals.find((re) => counts(re, text));
