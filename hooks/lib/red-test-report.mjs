// red-test-report — the sentences of a reply or a capture that report failing tests (KIT-T1484). A red test is a fault to
// fix, so a turn that relays one dispatches a fix agent or says why one already runs; the red-test-dispatch Stop hook
// uses this.
//
//   redTestReports(text, { raw }) -> [{ sentence, phrase }] the sentences that name a test and say it fails, oldest first
//   explainsFix(text)             -> true when the reply says a fix agent already runs or the failure is already owned
//
// A reply is read in its own voice (lib/prose-ask.mjs ownVoice): fenced and inline code, blockquotes and double-quoted
// text never count. A capture command is read raw (its text sits inside quotes). A sentence that describes a fix
// ("fixed", "now passes", "green"), a negated count ("0 failed", "no failures"), a conditional description of an
// assertion ("fails if", "fails when", "fails unless", "would fail") or test-writing talk ("write the failing test
// first", "should fail") is no report. Nor is a failure whose own line goes on to say it was repaired and passes ("I've
// given it the same fix, and it passes"); a repair not said to pass leaves the report standing.

import { ownVoice } from './prose-ask.mjs';

const TEST_NOUN = /\b(?:tests?|test files?|test suites?|suites?|specs?|assertions?|probes?)\b|\.test\.[a-z]+\b|\btests\/|\btest_\w+|\b\w+_tests?\b|\bcargo test\b/i;

const COUNT_FAIL = /\b[1-9]\d*\s*(?:(?:of|out of|\/)\s*\d+\s+)?(?:\w+\s+)?(?:fail(?:ed|ing|s)?|red)\b/i;
const RED_PHRASES = [
  COUNT_FAIL,
  /\b\d+\s*\/\s*\d+\s+(?:\w+\s+)?(?:fail\w*|red)\b/i,
  /\bfail\w*\s+\d+\s*(?:\/|of|out of)\s*\d+/i,
  /\b(?:fail(?!-)|failing|fails|failed|broken|red)\b/i,
  /\bpre-?existing\b[^.!?]{0,20}\b(?:fail\w*|red|broken)\b|\b(?:fail\w*|red|broken)\b[^.!?]{0,20}\bpre-?existing\b/i,
  /\btest failures?\b/i,
];

const FIXED = /\b(?:fixed|fixes|repaired|resolved|green|no longer|stopped failing|now pass\w*|all pass\w*|passes now)\b/i;
const STILL_RED = /\bstill\b|\b(?:not|\w+n't|never|yet to be|un)\s*(?:\w+\s+)?(?:fixed|repaired|resolved|green)\b|\bnot (?:yet )?passing\b/i;
const KEBAB_ID = /\b[\w]+(?:-[\w]+){2,}\b/g;
const GATE_TALK = /\bred[- ]test[- ](?:gate|check|hook|rule|report)\b/i;

const NOT_A_REPORT = [
  GATE_TALK,
  /\b(?:no|zero|none|nothing|without|never|not|0)\s+(?:\w+\s+){0,2}(?:fail\w*|red)\b/i,
  /\b(?:write|wrote|writing|add|added|adding|watch|watched)\s+(?:the |a |an )?(?:failing|red)\b/i,
  /\b(?:should|would|must|will|expected to|to) fail\b/i,
  /\bfails?\s+(?:if|when|unless)\b/i,
  /\bfail(?:s|ing)? first\b/i,
  /\bfail\w*\s+without\s+(?:the|this|that|its|their|my|a)\s+(?:[\w-]+\s+){0,2}?(?:fix|change|patch)\b/i,
  /\bnegative control\b/i,
];

const REPAIR = /\b(?:given|gave|applied)\s+(?:it|them|both)\s+(?:(?:the|a)\s+)?(?:\w+\s+)?(?:fix|repair)\b|\b(?:fixed|repaired)\s+(?:it|them|both)\b|\b(?:it|they)(?:['’]s|['’]re| is| are)?\s+(?:now\s+)?(?:fixed|repaired|now pass(?:es)?)\b/i;
const PASSES = /\b(?:pass(?:es|ed)?|green)\b/i;
const UNPROVED = /\b(?:not|never|still|yet|if|once|unless|until|when|will|would|should|could|can|must|to)\b|n['’]t\b|['’]ll\b/i;
const SEVERAL = /\b(?:them|both|they)\b/i;
const GOES_ON = /^(?:it|they|both|that|this)\b/i;

const FIX_EXPLANATIONS = [
  /\b(?:fix|repair)\w*\s+agent\b[^.!?\n]*\b(?:running|dispatched|working|in flight|queued|on it|owns|already)\b/i,
  /\b(?:already|currently)\s+(?:running|dispatched|being fixed|in flight|owned|has an? (?:fix|owner))\b/i,
  /\b(?:being|is) (?:fixed|repaired)\b/i,
  /\bagent\b[^.!?\n]*\b(?:is|are) (?:fixing|repairing)\b/i,
];

const SENTENCE_BREAK = /(?<=[.!?])\s+|\n+/;
const squash = (s) => s.replace(/\s+/g, ' ').trim();

const isFixDescription = (sentence) => FIXED.test(sentence) && !STILL_RED.test(sentence);

const phraseOf = (sentence) => {
  const bare = sentence.replace(KEBAB_ID, ' ');
  for (const re of RED_PHRASES) {
    const m = re.exec(bare);
    if (m) return m[0];
  }
  return null;
};

const reportOf = (sentence) => {
  if (!TEST_NOUN.test(sentence) || isFixDescription(sentence) || NOT_A_REPORT.some((re) => re.test(sentence))) return null;
  const phrase = phraseOf(sentence);
  return phrase ? { sentence, phrase } : null;
};

const says = (pattern, sentence) => pattern.test(sentence) && !UNPROVED.test(sentence) && !phraseOf(sentence);

// The reports of one line of a reply. A repair said to pass answers the report it follows, "both" or "them" every report
// before it on the line; the sentences between must go on about the test ("It ...").
function unrepairedOn(line) {
  const open = [];
  let sameSubject = false;
  let repaired = 0;
  for (const sentence of line.split(SENTENCE_BREAK).map(squash).filter(Boolean)) {
    const report = reportOf(sentence);
    if (report) {
      open.push(report);
      [sameSubject, repaired] = [true, 0];
      continue;
    }
    const repairs = says(REPAIR, sentence);
    sameSubject &&= repairs || GOES_ON.test(sentence);
    if (!sameSubject) continue;
    if (repairs) repaired = SEVERAL.test(sentence) ? open.length : 1;
    if (repaired && says(PASSES, sentence)) {
      open.length -= repaired;
      [sameSubject, repaired] = [false, 0];
    }
  }
  return open;
}

export function redTestReports(text, { raw = false } = {}) {
  if (typeof text !== 'string' || !text) return [];
  if (raw) return text.split(SENTENCE_BREAK).map(squash).filter(Boolean).map(reportOf).filter(Boolean);
  return ownVoice(text).split('\n').flatMap(unrepairedOn);
}

export const explainsFix = (text) => typeof text === 'string' && FIX_EXPLANATIONS.some((re) => re.test(ownVoice(text)));
