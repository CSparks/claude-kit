// open-fault-report — the sentences of a reply that name known faults still open (KIT-T1611, RDG-D194). Open faults are
// standing work: a reply that lists them while no agent works them is a turn that ends idle; the open-fault-dispatch
// Stop hook uses this.
//
//   openFaultReports(text) -> [{ sentence, phrase }] the sentences that say a fault is open, oldest first
//
// A sentence counts when it names an open state of a fault: "known faults", "open bugs", "the curb gap is still open",
// "Still open:", "not fixed", "unfixed", "still broken". "outstanding", "open" and "remains" count beside a fault noun
// only. The reply is read in its own voice (lib/prose-ask.mjs ownVoice): fenced and inline code, blockquotes and
// double-quoted text never count. No report: a negated fault ("no known faults", "nothing open"), a fix description
// ("the known fault is fixed") with no still-open phrase, a non-fault thing still open ("the questionnaire is still
// open"), and talk about the gate itself. Red tests are read by lib/red-test-report.mjs, not here.

import { ownVoice } from './prose-ask.mjs';

const FAULT_NOUN = '(?:faults?|bugs?|defects?|regressions?|issues?|crash(?:es)?|freezes?|hangs?|panics?|glitch(?:es)?|breakages?|problems?)';
const FAULT = new RegExp(`\\b${FAULT_NOUN}\\b`, 'i');

const STILL_OPEN = /\bnot (?:yet )?(?:fixed|resolved|repaired)\b|\bunfixed\b|\bunresolved\b|\bstill (?:open|broken|failing|crash\w*|freez\w*|hang\w*)\b|\bremains? open\b/i;
const ALWAYS_OPEN = [
  new RegExp(`\\b(?:known|open|outstanding|unfixed|unresolved|remaining)\\s+(?:\\w+\\s+){0,2}?${FAULT_NOUN}\\b`, 'i'),
  STILL_OPEN,
];
const OPEN_BESIDE_FAULT = /\bremain(?:s|ing)?\b|\boutstanding\b|\bopen\b/i;
const FIXED = /\b(?:fixed|resolved|repaired|closed)\b/i;
const OPEN_THING = /\b(?:questionnaires?|questions?|decisions?|pull requests?|PRs?|prompts?|dialogs?|windows?|tabs?|sessions?|branch(?:es)?|polls?|ports?|connections?|discussions?|threads?|files?|designs?|mock-?ups?|pages?|links?|urls?|panels?|servers?|doors?|browsers?|previews?)\b[^.!?;]{0,30}\b(?:still|remains?) open\b/i;
const STAYS_OPEN = /\b(?:still|remains?) open\b/i;
const FAULT_SUBJECT = new RegExp(`\\b${FAULT_NOUN}\\b|\\b(?:failing|failed|red) tests?\\b|\\bfailures?\\b|\\berrors?\\b|\\btickets?\\b`, 'i');
const TICKET_ID = /\b[A-Z]{2,}-[A-Z]\d+\b/;
const FAULT_SUBJECT_WINDOW = 60;

const FAULT_KIND = '(?:(?:failing |red )?tests?|bugs?|faults?|tickets?|issues?|regressions?|defects?|failures?|crash(?:es)?|errors?)';
const GATE_TALK = /\b(?:the|this|that) (?:gate|hook|scanner|check|rule)\b|\b(?:it|which|that) (?:still |also |now |only )?(?:blocks|flags|catches|passes)\b/i;
const EXAMPLE_LIST = new RegExp(`\\ban? ${FAULT_KIND}(?:\\s*,\\s*an? ${FAULT_KIND})+\\s*,?\\s*(?:or|and)\\s+an? ${FAULT_KIND}\\b`, 'i');

const NOT_A_REPORT = [
  GATE_TALK,
  EXAMPLE_LIST,
  new RegExp(`\\b(?:no|zero|none|nothing|without|never|0)\\s+(?:\\w+\\s+){0,2}?(?:${FAULT_NOUN}|open|outstanding|remain\\w*)\\b`, 'i'),
  /\b(?:all|every|each)\s+(?:\w+\s+){0,2}?(?:fixed|resolved|closed)\b/i,
  /\bopen[- ]faults?[- ](?:gate|check|hook|rule|report|scanner)\b|\bidle[- ]turn (?:gate|check)\b/i,
];

const isFixDescription = (sentence) => FIXED.test(sentence) && !STILL_OPEN.test(sentence);

// A non-fault thing (a page, a tab, a server) staying open is no fault, unless a fault word or ticket id sits just before "still open".
function thingStaysOpen(sentence) {
  const thing = OPEN_THING.exec(sentence);
  if (!thing) return false;
  const end = thing.index + STAYS_OPEN.exec(thing[0]).index;
  const before = sentence.slice(Math.max(0, end - FAULT_SUBJECT_WINDOW), end);
  return !FAULT_SUBJECT.test(before) && !TICKET_ID.test(before);
}

const KEBAB_ID = /\b[\w]+(?:-[\w]+){2,}\b/g;
const SENTENCE_BREAK = /(?<=[.!?;])\s+|\n+/;
const squash = (s) => s.replace(/\s+/g, ' ').trim();

function phraseOf(sentence) {
  const bare = sentence.replace(KEBAB_ID, ' ');
  if (isFixDescription(bare) || NOT_A_REPORT.some((re) => re.test(bare)) || thingStaysOpen(bare)) return null;
  for (const re of ALWAYS_OPEN) {
    const m = re.exec(bare);
    if (m) return m[0];
  }
  if (!FAULT.test(bare)) return null;
  const m = OPEN_BESIDE_FAULT.exec(bare);
  return m ? m[0] : null;
}

export function openFaultReports(text) {
  if (typeof text !== 'string' || !text) return [];
  return ownVoice(text).split(SENTENCE_BREAK).map(squash).filter(Boolean).flatMap((sentence) => {
    const phrase = phraseOf(sentence);
    return phrase ? [{ sentence, phrase }] : [];
  });
}
