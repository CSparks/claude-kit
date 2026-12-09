// question-skeleton — the fixes `q gates question --draft` can make to a refused draft without judging its content
// (KIT-T1875): a "(Recommended)" marker written in an option description moves to that option's label, and a marked option
// that is not first in a single-select question moves to the front. Which option to recommend, the examples, the citations and
// the wording stay the writer's; each refusal names them.
//
//   fixedQuestions(questions) -> { questions, changes: [string] } a copy with the moves made, one line per change

import { RECOMMENDED_MARKER } from './question-checks.mjs';

const DESC_MENTION = /\brecommended\b/i;
const marked = (o) => String(o?.label || '').trim().toLowerCase().startsWith(RECOMMENDED_MARKER.toLowerCase());
const nameOf = (q, i) => q?.header || q?.question || `question ${i + 1}`;

function fixOne(q, i, changes) {
  const options = Array.isArray(q?.options) ? q.options.map((o) => ({ ...o })) : [];
  if (!options.length) return q;
  let at = options.findIndex(marked);
  if (at === -1) {
    const described = options.filter((o) => DESC_MENTION.test(String(o?.description || '')));
    if (described.length !== 1) return { ...q, options };
    at = options.indexOf(described[0]);
    options[at].label = `${RECOMMENDED_MARKER} ${String(options[at].label || '').trim()}`;
    changes.push(`"${nameOf(q, i)}": the marker moved from the description of "${described[0].label}" to its label`);
  }
  if (!q.multiSelect && at > 0) {
    const [chosen] = options.splice(at, 1);
    options.unshift(chosen);
    changes.push(`"${nameOf(q, i)}": "${chosen.label}" moved first`);
  }
  return { ...q, options };
}

export function fixedQuestions(questions) {
  const changes = [];
  const fixed = (Array.isArray(questions) ? questions : []).map((q, i) => fixOne(q, i, changes));
  return { questions: fixed, changes };
}
