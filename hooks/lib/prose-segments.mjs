// prose-segments.mjs — shell text whose quoted spans are prose for the write scan, never file operands.
//
//   maskKitProse(segment, cwd, shell, writeWord) -> string
//     The segment with the content of the quoted spans that are prose blanked (same length, quotes and everything else kept), so
//     the scan still judges the WHOLE segment and only prose can no longer read as a tool word or an operand. Prose is:
//       - the quoted arguments of a kit verb (`t`, `cap`, `q`: kit-led.mjs) that starts a command at a real opener inside the
//         segment: after a PowerShell assignment whose left side is the segment's first word (`$id = t new ...`), after a bash
//         `NAME=$(` (`NAME=t cp` is an env prefix, no opener), or in the block of a control statement that opens the segment
//         (`foreach (...) { t ...`, `try { t ...`). The call ends at the first unquoted `(`, `{`, `}`, `)` or backtick, so no
//         nested command text is inside it; it is masked only when no write-tool word (`writeWord`, a RegExp) stands in it
//         outside the quotes. A span that is the target of a `>` or `<` is never prose;
//       - the string literal of a segment that only stores that literal in a variable (`$d = "prose"`, `x='a b'`).
//     A double-quoted span holding a substitution (`$(`, a backtick, `<(`, `>(`) is code and stays. A segment whose quotes do
//     not pair simply (an escaped quote) is returned unchanged.

import { kitLed } from './kit-led.mjs';

const OPENER = /[{(=]\s*(?=[^\s{(=])/g;
const ESCAPED_QUOTE = /[\\`]["']/;
export const RUNS_TEXT = /\$\(|`|[<>]\(/;
const REDIRECT_BEFORE = /[<>]\s*$/;
const CALL_ENDERS = new Set(['}', ')', '(', '{', '`']);
const BLANK = 'x';
const CONTROL = 'if|elseif|else|foreach|for|while|until|do|try|catch|finally|switch';
const ASSIGNMENT = {
  powershell: { literal: /^\s*\$[\w:]+\s*=\s*@?(?:"[^"]*"|'[^']*')@?\s*$/, head: /^\s*\$[\w:]+\s*=\s*(?:\$?\(\s*)?$/ },
  bash: { literal: /^[A-Za-z_]\w*=(?:"[^"]*"|'[^']*')\s*$/, head: /^[A-Za-z_]\w*=\$\(\s*$/ },
};
const BLOCK_HEAD = new RegExp(`^\\s*(?:${CONTROL})\\b[^{}]*\\{\\s*$`, 'i');

/** The quoted spans `{ start, end, quote }` (quotes included, UTF-16 indexes); null when a quote never closes. */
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

const maskable = (text, { start, end, quote }) => !REDIRECT_BEFORE.test(text.slice(0, start)) && !(quote === '"' && RUNS_TEXT.test(text.slice(start, end)));

function blank(text, spans, from, to) {
  const chars = text.split('');
  for (const span of spans) {
    if (span.start < from || span.end >= to || !maskable(text, span)) continue;
    for (let i = span.start + 1; i < span.end; i++) if (chars[i] !== '\n' && chars[i] !== '\r') chars[i] = BLANK;
  }
  return chars.join('');
}

const outsideQuotes = (text, spans, from, to) => {
  let out = '';
  let at = from;
  for (const span of spans.filter((s) => s.start >= from && s.end < to)) { out += text.slice(at, span.start); at = span.end + 1; }
  return out + text.slice(at, to);
};

function kitCallRange(text, spans, cwd, rules, writeWord) {
  const quoted = (at) => spans.some((s) => at >= s.start && at <= s.end);
  for (const match of text.matchAll(OPENER)) {
    const start = match.index + match[0].length;
    const head = text.slice(0, start);
    if (quoted(match.index) || !(rules.head.test(head) || BLOCK_HEAD.test(head)) || !kitLed(text.slice(start), cwd)) continue;
    let end = start;
    while (end < text.length && !(CALL_ENDERS.has(text[end]) && !quoted(end))) end++;
    return writeWord.test(outsideQuotes(text, spans, start, end)) ? null : [start, end];
  }
  return null;
}

export function maskKitProse(segment, cwd, shell, writeWord) {
  const text = String(segment);
  const spans = ESCAPED_QUOTE.test(text) ? null : quoteSpans(text);
  if (!spans || !spans.length) return text;
  const rules = ASSIGNMENT[shell === 'powershell' ? 'powershell' : 'bash'];
  if (rules.literal.test(text)) return blank(text, spans, 0, text.length + 1);
  const range = kitCallRange(text, spans, cwd, rules, writeWord);
  return range ? blank(text, spans, range[0], range[1]) : text;
}
