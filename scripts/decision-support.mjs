// decision-support.mjs: a decision that quotes the maintainer states as ruled only what the quote holds (KIT-T2497).
// Readers take a title for the ruling, so a title clause that shares no subject word with his quoted words refuses the
// record. Such a sentence of the summary or the **Decision:** paragraph is kept and marked NOT_HIS after it.
//
// What this judges: whether a clause of MIN_TERMS subject words or more has ANY of them in the quotes. It cannot tell a
// negation ("not one program" quoted, "one program" recorded), a claim built from his words plus one new one, a
// shorter clause, or a quote he never said: a clause left unmarked is not thereby his.
//
// The quotes are every "quoted span" and `>` line of the **Maintainer:** and **Later:** paragraphs, a question quoted there
// with his answer included: "Go for it" supports what he was asked, so the draft quotes that too.
//
//   maintainerQuotes(body)       -> his quoted words, '' when the body quotes none (then nothing below judges)
//   unsupported(text, body)      -> the clauses of `text` the quotes do not hold
//   titleProblem(title, body)    -> a refusal sentence, or ''
//   markedTitle(title, body)     -> { text, clauses }: the title, with one mark after it naming the parts the quotes do not hold
//   marked(text, body)           -> { text, clauses }: `text` with each unsupported clause marked
//   markedDecision(body)         -> { body, clauses }: the same for the **Decision:** paragraph
//   tellMarked(verb, clauses)    -> names the marked clauses to the writer, on stderr

import { subjectTerms } from './t-decide-terms.mjs';

export const NOT_HIS = '[not his words]';
const MIN_TERMS = 3;
const MIN_STEM = 3;
const LABEL_NEXT = /\n\s*\*\*[A-Za-z][\w' -]*:\*\*/;
const QUOTING_LABEL = /\*\*(?:Maintainer|Later):\*\*/g;
const ALREADY_MARKED = /not his words|\bassistant\b|claude's (?:reading|wording|inference)/i;
const ITEM_ID = /\b[A-Z]+-[A-Z]\d+\b/g;
// A clause ends at a mark with space after it, at a dash between spaces, or at the end of its line; a title part at a comma too.
const TITLE_PART = /[,;:.](?=\s|$)|\s—\s/;
const CLAUSE = /\S[^\n]*?(?:[.;:!?](?=\s|$)|(?=\s—\s)|(?=\s*(?:\n|$)))/g;

const paragraphAt = (body, from) => {
  const rest = body.slice(from);
  const end = rest.search(LABEL_NEXT);
  return end < 0 ? rest : rest.slice(0, end);
};

export function maintainerQuotes(body) {
  const text = String(body || '');
  return [...text.matchAll(QUOTING_LABEL)].flatMap((label) => {
    const paragraph = paragraphAt(text, label.index + label[0].length);
    return [...paragraph.matchAll(/["“]([^"”]+)["”]/g), ...paragraph.matchAll(/^\s*>\s*(.+)$/gm)].map((m) => m[1]);
  }).join(' ');
}

const stem = (word) => {
  const cut = word.replace(/(?:ing|ed|es|ly|s|e)$/, '');
  return cut.length >= MIN_STEM ? cut : word;
};
const stems = (text) => new Set([...subjectTerms(String(text).replace(ITEM_ID, ' '))].map(stem));

const judge = (body) => {
  const quotes = maintainerQuotes(body);
  if (!quotes) return () => false;
  const his = stems(quotes);
  return (clause) => {
    const own = [...stems(clause)];
    return own.length >= MIN_TERMS && !ALREADY_MARKED.test(clause) && !own.some((word) => his.has(word));
  };
};

export const unsupported = (text, body) => (String(text || '').match(CLAUSE) || []).filter(judge(body));

const TITLE_MARK = /\s*\[not his words: [^\]]*\]\s*$/;
const unmarkedTitle = (title) => String(title || '').replace(TITLE_MARK, '');

export function titleProblem(title, body) {
  const clauses = unsupported(unmarkedTitle(title), body);
  if (!clauses.length) return '';
  return [
    `the title states as ruled what his quoted words do not hold: ${clauses.map((c) => `"${c}"`).join(', ')}.`,
    `  his words: "${maintainerQuotes(body)}"`,
    '  Readers take the title for the ruling. Title it in his words, and put what you concluded in an **Assistant-added:** paragraph.',
    '  If he approved something you put to him, quote that in the **Maintainer:** paragraph with his answer: asked "<what you put to him>", he said "<his answer>".',
  ].join('\n');
}

// One mark after the title names every unheld part of it, a part of one subject word included ("one program each"). The mark a
// title already carries is judged again: the quotes may have grown.
export function markedTitle(marked, body) {
  const title = unmarkedTitle(marked);
  const quotes = maintainerQuotes(body);
  const his = stems(quotes);
  const clauses = !quotes || ALREADY_MARKED.test(title) ? [] : title.split(TITLE_PART).map((part) => part.trim())
    .filter((part) => { const own = [...stems(part)]; return own.length > 0 && !own.some((word) => his.has(word)); });
  return { text: clauses.length ? `${title} [not his words: ${clauses.join('; ')}]` : title, clauses };
}

export function marked(text, body) {
  const isUnsupported = judge(body);
  const clauses = [];
  const out = String(text || '').replace(CLAUSE, (clause, at, whole) => {
    if (!isUnsupported(clause) || whole.slice(at + clause.length).trimStart().startsWith(NOT_HIS)) return clause;
    clauses.push(clause);
    return `${clause} ${NOT_HIS}`;
  });
  return { text: out, clauses };
}

export function tellMarked(verb, clauses) {
  if (!clauses.length) return;
  process.stderr.write(`${verb}: marked ${NOT_HIS}, for no subject word of theirs is in his quoted words:\n${clauses.map((c) => `  "${c}"\n`).join('')}  Say it in his words, or move it to an **Assistant-added:** paragraph.\n`);
}

export function markedDecision(body) {
  const label = /\*\*Decision:\*\*/.exec(body);
  if (!label) return { body, clauses: [] };
  const from = label.index + label[0].length;
  const paragraph = paragraphAt(body, from);
  const { text, clauses } = marked(paragraph, body);
  return { body: `${body.slice(0, from)}${text}${body.slice(from + paragraph.length)}`, clauses };
}
