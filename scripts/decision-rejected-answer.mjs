// decision-rejected-answer.mjs — an answer that rejects its question is not a ruling (KIT-T2519). A decision whose
// `**Maintainer:**` paragraph quotes one is refused until the draft carries the answer to the question put again,
// `[re-asked: "<his words>"]`, or says what that question leaves open, `[not-ruled: <what>]`.
//
//   rejectedAnswerProblem(body) -> a refusal sentence, or '' when no quoted answer rejects its question

import { rejectionIn } from '../hooks/lib/answer-rejections.mjs';
import { maintainerParagraph } from './decision-attribution.mjs';

const QUOTED = /["“]([^"”]+)["”]/g;
const BLOCKQUOTE = /^\s*>\s*(.+)$/gm;
const RE_ASKED = /\[re-asked:\s*["“]([^"”]*[^"”\s][^"”]*)["”][^\]]*\]/i;
const NOT_RULED = /\[not-ruled:\s*[^\]\s][^\]]*\]/i;

const quotes = (paragraph) => [QUOTED, BLOCKQUOTE].flatMap((form) => [...paragraph.matchAll(form)].map((m) => m[1]));

export function rejectedAnswerProblem(body) {
  const rejected = quotes(maintainerParagraph(body).replace(RE_ASKED, '')).find(rejectionIn);
  if (!rejected || NOT_RULED.test(body)) return '';
  const again = String(body).match(RE_ASKED)?.[1];
  if (again && !rejectionIn(again)) return '';
  return `the quoted answer "${rejected.trim()}" rejects its question or says it could not be followed, so it rules on nothing, any instruction beside it included (KIT-T2519). Ask again, with a plainer summary and options, then add [re-asked: "<his answer, verbatim>"] to the body; or record only what other answers settled and add [not-ruled: <what this question leaves open>]`;
}
