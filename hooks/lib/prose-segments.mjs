// prose-segments.mjs — shell text whose quoted spans are prose for the write scan, never file operands.
//
//   maskKitProse(segment, cwd, shell) -> string
//     The segment with the content of the quoted spans that are prose blanked (same length, quotes and everything else kept), so
//     the scan still judges the WHOLE segment and only prose can no longer read as a tool word or an operand. Prose is:
//       - the quoted spans of a kit verb (`t`, `cap`, `q`: kit-led.mjs) that starts a command at a real opener inside the
//         segment, that is, after an assignment whose left side is the segment's first word (`$id = t new ...`, `id=$(t q ...)`)
//         or in the block of a control statement that opens the segment (`foreach (...) { t ...`, `try { t ...`), up to the first
//         unquoted `}` or `)`;
//       - the string literal of a segment that only stores that literal in a variable (`$d = "prose"`, `x='a b'`).
//     A double-quoted span holding a substitution (`$(`, a backtick, `<(`, `>(`) is code and stays. A segment whose quotes do
//     not pair simply (an escaped quote) is returned unchanged.

import { kitLed } from './kit-led.mjs';

const OPENER = /[{(=]\s*(?=[^\s{(=])/g;
const ESCAPED_QUOTE = /[\\`]["']/;
const RUNS_TEXT = /\$\(|`|[<>]\(/;
const CLOSERS = new Set(['}', ')']);
const BLANK = 'x';
const CONTROL = 'if|elseif|else|foreach|for|while|until|do|try|catch|finally|switch';
const ASSIGNMENT = {
  powershell: { literal: /^\s*\$[\w:]+\s*=\s*@?(?:"[^"]*"|'[^']*')@?\s*$/, head: /^\s*\$[\w:]+\s*=\s*(?:\$?\(\s*)?$/ },
  bash: { literal: /^[A-Za-z_]\w*=(?:"[^"]*"|'[^']*')\s*$/, head: /^[A-Za-z_]\w*=(?:\$\(\s*)?$/ },
};
const BLOCK_HEAD = new RegExp(`^\\s*(?:${CONTROL})\\b[^{}]*\\{\\s*$`, 'i');

/** The quoted spans `{ start, end, quote }` (quotes included); null when a quote never closes. */
function quoteSpans(text) {
  const spans = [];
  let open = null;
  for (let i = 0; i < text.length; i++) {
    const ch = text[i];
    if (open) {
      if (ch === open.quote) { spans.push({ ...open, end: i }); open = null; }
    } else if (ch === '"' || ch === "'") open = { start: i, quote: ch };
  }
  return open ? null : spans;
}

function blank(text, spans, from, to) {
  const chars = [...text];
  for (const { start, end, quote } of spans) {
    if (start < from || end >= to) continue;
    if (quote === '"' && RUNS_TEXT.test(text.slice(start, end))) continue;
    for (let i = start + 1; i < end; i++) if (chars[i] !== '\n' && chars[i] !== '\r') chars[i] = BLANK;
  }
  return chars.join('');
}

function kitCallRange(text, spans, cwd, rules) {
  const quoted = (at) => spans.some((s) => at >= s.start && at <= s.end);
  for (const match of text.matchAll(OPENER)) {
    const start = match.index + match[0].length;
    const head = text.slice(0, start);
    if (quoted(match.index) || !(rules.head.test(head) || BLOCK_HEAD.test(head)) || !kitLed(text.slice(start), cwd)) continue;
    let end = start;
    while (end < text.length && !(CLOSERS.has(text[end]) && !quoted(end))) end++;
    return [start, end];
  }
  return null;
}

export function maskKitProse(segment, cwd, shell) {
  const text = String(segment);
  const spans = ESCAPED_QUOTE.test(text) ? null : quoteSpans(text);
  if (!spans || !spans.length) return text;
  const rules = ASSIGNMENT[shell === 'powershell' ? 'powershell' : 'bash'];
  if (rules.literal.test(text)) return blank(text, spans, 0, text.length + 1);
  const range = kitCallRange(text, spans, cwd, rules);
  return range ? blank(text, spans, range[0], range[1]) : text;
}
