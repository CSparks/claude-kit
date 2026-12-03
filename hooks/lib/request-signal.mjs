// request-signal — which capture signal, if any, makes a maintainer message an actionable request (request-gate.mjs).
// A signal whose match is only a time phrase ("at some point", "eventually", "in the future", "down the road") is
// storytelling or design description ("there was a kink in the plan at some point") unless a sentence holding it
// also asks: someone addressed or committed (we, you, let's, I'd, I want, please) or a need stated (needs, should,
// has to). Holds for the built-in signals and for a project's own `capture.signals` list alike.
//
//   requestSignal(signals, text) -> the first signal (RegExp) that counts, or undefined

const TIME_ONLY = /^(?:at some point|eventually|in the future|down the (?:road|line))$/i;
const ASK_CUE = /\b(?:we|you|us|let'?s|i'?d|i want|i need|please|needs?|should|has to|have to|gotta|wants?)\b/i;

const sentencesOf = (text) => text.split(/(?<=[.!?])\s+|\n+/).filter(Boolean);

function counts(re, text) {
  const m = re.exec(text);
  if (!m) return false;
  if (!TIME_ONLY.test(m[0].trim())) return true;
  return sentencesOf(text).some((s) => re.test(s) && ASK_CUE.test(s));
}

export const requestSignal = (signals, text) => signals.find((re) => counts(re, text));
