// md-fidelity — a reformat of an item body may change markdown and whitespace, never the words (KIT-D188).
//
//   words(text)                 -> the word sequence of a body with markdown markers, list enumerators and whitespace stripped
//   checkFidelity(before, after) -> { ok, problems, diff }: ok when the word sequences are equal, the `## ` heading lines are
//                                  the same, every `[ ]`/`[x]` checkbox keeps its state and the number of backticks and of
//                                  `**` bold markers is unchanged; `diff` shows where the words part
//
// Stripped before comparing: `*`, `` ` ``, `~` and word-edge `_`; a line's leading `#`, `>`, `-`, `+`, `*` and `1.` markers;
// table rules and pipes; horizontal rules; and enumerators written `(1)`, `1)` or `(a)` (a list may replace "(1) a (2) b").
// A trailing comma or semicolon on a word is not part of it (a list item may end where a clause did). A bare `5.` inside a line
// stays a word, so a changed number is caught; so does every other character of a word, a colon and a full stop included.

const LINE_LEAD = /^\s*(?:#{1,6}\s+|>\s?|[-*+]\s+|\d+[.)]\s+)/;
const RULE_LINE = /^\s*(?:[-*_]{3,}|\|?[\s:|-]*-[\s:|-]*\|?)\s*$/;
const ENUMERATOR = /(^|\s)\(?(?:\d{1,2}|[a-z])\)(?=\s|$)/gi;
const MARKS = /[*`~]/g;
const EDGE_UNDERSCORE = /(^|[\s(\[])_+|_+(?=[\s.,;:!?)\]]|$)/g;
const MARKER_ONLY = /^[#>|+-]+$/;
const TRAILING_JOIN = /[,;]+$/;
const HEADING = /^## .*$/;
const CHECKBOX = /\[( |x|X)\]/g;
const DIFF_CONTEXT = 6;
const DIFF_SPAN = 40;

function stripLine(line) {
  if (RULE_LINE.test(line)) return '';
  let out = line;
  for (let i = 0; i < 3 && LINE_LEAD.test(out); i += 1) out = out.replace(LINE_LEAD, '');
  return out;
}

export function words(text) {
  return String(text)
    .replace(/\r/g, '')
    .split('\n')
    .map(stripLine)
    .join('\n')
    .replace(MARKS, '')
    .replace(EDGE_UNDERSCORE, '$1')
    .replace(ENUMERATOR, '$1')
    .split(/\s+/)
    .map((w) => w.replace(TRAILING_JOIN, ''))
    .filter((w) => w && !MARKER_ONLY.test(w));
}

// Inline markers a reformat must leave alone: a backtick added around a path or word changes what the text says.
const MARKERS = [['backtick', /`/g], ['`**` bold marker', /\*\*/g]];
const countOf = (text, mark) => (String(text).match(mark) || []).length;

const headings = (text) => String(text).replace(/\r/g, '').split('\n').map((l) => l.trimEnd()).filter((l) => HEADING.test(l));
const checkboxes = (text) => [...String(text).matchAll(CHECKBOX)].map((m) => m[1].toLowerCase());

function wordDiff(before, after) {
  let start = 0;
  while (start < before.length && start < after.length && before[start] === after[start]) start += 1;
  let endB = before.length;
  let endA = after.length;
  while (endB > start && endA > start && before[endB - 1] === after[endA - 1]) { endB -= 1; endA -= 1; }
  const show = (list, from, to) => list.slice(from, Math.min(to, from + DIFF_SPAN)).join(' ') + (to - from > DIFF_SPAN ? ' …' : '');
  const lead = before.slice(Math.max(0, start - DIFF_CONTEXT), start).join(' ');
  return [`first difference at word ${start + 1} (after: ${lead || 'the start'})`, `  before: ${show(before, start, endB) || '(nothing)'}`, `  after:  ${show(after, start, endA) || '(nothing)'}`].join('\n');
}

export function checkFidelity(before, after) {
  const problems = [];
  const wasWords = words(before);
  const nowWords = words(after);
  const sameWords = wasWords.length === nowWords.length && wasWords.every((w, i) => w === nowWords[i]);
  if (!sameWords) problems.push(`the words differ: ${wasWords.length} before, ${nowWords.length} after`);
  if (headings(before).join('\n') !== headings(after).join('\n')) problems.push('the `## ` section headings differ');
  if (checkboxes(before).join('') !== checkboxes(after).join('')) problems.push('a checkbox was added, removed or toggled');
  for (const [name, mark] of MARKERS) {
    const was = countOf(before, mark);
    const now = countOf(after, mark);
    if (was !== now) problems.push(`the ${name} count changed (${was} before, ${now} after): a reformat adds and removes no ${name}`);
  }
  return { ok: problems.length === 0, problems, diff: sameWords ? '' : wordDiff(wasWords, nowWords) };
}
