// clause-excerpt — the stretch of a long clause that holds the words a questionnaire shares with it, so a listing shows the
// part of a ruling that touches the question instead of its first words. `stems` are folded stems (foldedStems).
//
//   clauseExcerpt(clause, stems, width) -> the run of whole words of at most `width` characters holding the most words whose
//                                          stem is in `stems`; the whole clause when it fits; "…" marks a cut end

import { foldedStems } from './question-grounding.mjs';

const ELLIPSIS = '…';

export function clauseExcerpt(clause, stems, width) {
  const text = String(clause).replace(/\s+/g, ' ').trim();
  if (text.length <= width) return text;
  const wanted = new Set(stems);
  const words = text.split(' ').map((w) => ({ w, hit: [...foldedStems(w)].some((s) => wanted.has(s)) ? 1 : 0 }));
  let best = { from: 0, to: 0, hits: -1 };
  for (let from = 0; from < words.length; from++) {
    let to = from;
    let len = 0;
    let hits = 0;
    while (to < words.length && len + words[to].w.length + 1 <= width) { len += words[to].w.length + 1; hits += words[to].hit; to++; }
    if (hits > best.hits) best = { from, to, hits };
  }
  const body = words.slice(best.from, best.to).map((x) => x.w).join(' ');
  return `${best.from > 0 ? ELLIPSIS : ''}${body}${best.to < words.length ? ELLIPSIS : ''}`;
}
