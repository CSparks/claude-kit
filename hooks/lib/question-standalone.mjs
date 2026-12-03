// question-standalone — each question of a questionnaire makes sense with nothing else on screen (KIT-D182, KIT-T1741). The
// maintainer may see only the dialog while it is open, so the question line names what is being decided in plain words and
// each option description says what that option does on a concrete example. The summary block still goes above the call,
// never inside it (KIT-D173); this judges only that the dialog stands alone. Deterministic: word counts and fixed patterns.
//
//   standaloneProblems(questions) -> [{ header, where, why }] one entry per question line or option that does not stand alone
//   STANDALONE_RULE               -> the rule as one line, for the block message and `q gates question`
//
// An option shows an example when its description holds a number, a quoted name ("Save as ensemble", `ClaimGrid`), a named
// thing (a capitalised word inside a sentence: Song mode, MIDI, GrooveGrid; the speaker names Chris and Claude do not count),
// or a marker phrase (for example, for instance, e.g., such as, like, including).

import { STANDALONE_OPTION_MIN_WORDS, STANDALONE_QUESTION_MIN_WORDS } from './question-checks.mjs';

const TAG = /\[[a-z-]+:[^\]]*\]/gi;
const MARKER = /\bfor example\b|\bfor instance\b|\be\.g\.|\bsuch as\b|\blike\b|\bincluding\b/i;
const NUMBER = /\d/;
const QUOTED = /"[^"]{2,}"|“[^”]{2,}”|`[^`]{2,}`|(?:^|[\s(])'[^']{2,}'(?=$|[\s.,;:!?)])/;
const SUMMARY_REFERENCE = /\b(?:see|as|described|explained|listed|shown|outlined|mentioned)\s+(?:above|below|earlier)\b|\b(?:the|this|my) summary\b/;
const LETTERED_OPTION = /\b[Oo]ption [A-D]\b/;
const SPEAKERS = new Set(['I', 'Chris', 'Claude']);
const SENTENCE_END = /[.!?]$/;
const LETTERED = /^[A-Z]$/;

export const STANDALONE_RULE = `the dialog makes sense alone (KIT-D182): each question line names what is being decided in plain words (at least ${STANDALONE_QUESTION_MIN_WORDS} words), and each option description says what that option does on a concrete example (at least ${STANDALONE_OPTION_MIN_WORDS} words with a number, a quoted name, a named thing such as Song mode, or "for example" / "such as"); neither points at the summary ("see above", "the summary", "Option A")`;

const plain = (text) => String(text || '').replace(TAG, ' ').replace(/\s+/g, ' ').trim();
const wordsOf = (text) => plain(text).split(' ').filter(Boolean);

function namesSomething(words) {
  return words.some((word, i) => {
    if (i === 0 || SENTENCE_END.test(words[i - 1])) return false;
    const bare = word.replace(/^[("'“]+|[)"'”.,;:!?]+$/g, '');
    return /^[A-Z]/.test(bare) && !SPEAKERS.has(bare) && !LETTERED.test(bare);
  });
}

const hasExample = (text) => MARKER.test(text) || NUMBER.test(text) || QUOTED.test(text) || namesSomething(wordsOf(text));

function questionWhy(text) {
  const count = wordsOf(text).length;
  if (count < STANDALONE_QUESTION_MIN_WORDS) return `the question line has ${count} word${count === 1 ? '' : 's'}; name what is being decided in plain words`;
  if (SUMMARY_REFERENCE.test(plain(text))) return 'the question line points at the summary; say what is being decided in the line itself';
  return '';
}

function optionWhy(description) {
  const text = plain(description);
  const count = wordsOf(text).length;
  if (count < STANDALONE_OPTION_MIN_WORDS) return `the description has ${count} word${count === 1 ? '' : 's'}; say what this option does`;
  if (SUMMARY_REFERENCE.test(text) || LETTERED_OPTION.test(text)) return 'the description points at the summary; say what this option does in the description itself';
  if (!hasExample(text)) return 'the description gives no concrete example of the effect (a number, a quoted name, a named thing, or "for example" / "such as")';
  return '';
}

export function standaloneProblems(questions) {
  const problems = [];
  for (const q of Array.isArray(questions) ? questions : []) {
    const header = q?.header || plain(q?.question).slice(0, 40);
    const asked = questionWhy(q?.question);
    if (asked) problems.push({ header, where: 'question', why: asked });
    for (const o of Array.isArray(q?.options) ? q.options : []) {
      const why = optionWhy(o?.description);
      if (why) problems.push({ header, where: `option "${o?.label || ''}"`, why });
    }
  }
  return problems;
}
