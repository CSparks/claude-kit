// md-labels — a decision body keeps each bold label (`**Decision:**`, `**Maintainer:**`, `**Why:**` ...) on its own paragraph
// (KIT-D188), so the web UI shows blocks instead of one slab.
//
//   labelParagraphs(body) -> the body with a blank line before every label that follows other text: a label that starts a line
//                            under a non-blank line, and a label that follows the end of a sentence on the same line

const LABEL = String.raw`\*\*[A-Z][\w' -]{0,40}:\*\*`;
const LABEL_LINE = new RegExp(`^${LABEL}`);
const AFTER_SENTENCE = new RegExp(`([.!?)"”'])[ \\t]+(${LABEL})`, 'g');
const FENCE = /^\s*```/;

export function labelParagraphs(body) {
  const out = [];
  let fenced = false;
  for (const line of body.replace(AFTER_SENTENCE, '$1\n\n$2').split('\n')) {
    if (FENCE.test(line)) fenced = !fenced;
    if (!fenced && LABEL_LINE.test(line) && out.length && out[out.length - 1].trim() !== '') out.push('');
    out.push(line);
  }
  return out.join('\n');
}
