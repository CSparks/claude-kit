// prose-segments.mjs — shell text whose quoted spans are prose for the write scan, never file operands.
//
//   embeddedKitCall(segment, cwd) -> { head, call, rest } | null
//     A kit verb (`t`, `cap`, `q`, kit-led.mjs) that does not lead its segment but starts a command inside it: after a block
//     opener (`foreach (...) { t new ...`, `try { t ...`), a substitution (`(t q x)`, `$(t q x)`), a call operator or an
//     assignment (`$id = t new feature "..."`). `call` runs from the verb to the first unquoted `}` or `)`, `head` is what
//     precedes it and `rest` what follows. Null when quotes do not pair simply (an escaped quote): the segment is judged whole.
//   assignsText(segment) -> boolean
//     A segment that only stores a string literal in a variable (`$d = "prose"`, `$d = @'...'@`, `x='a b'`): no command runs,
//     unless a double-quoted string holds a substitution. Only one plain literal counts: `"a" + (cp x y)` is judged whole.

import { kitLed } from './kit-led.mjs';

const CANDIDATE = /(?:[{(&]\s*|=\s+)(?=[^\s{(&=])/g;
const ESCAPED_QUOTE = /[\\`]["']/;
const STRING_ASSIGNMENT = /^\s*(?:\$[\w:]+|[A-Za-z_]\w*)\s*=\s*@?(?:"([^"]*)"|'[^']*')@?\s*$/;
const RUNS_TEXT = /\$\(|`|[<>]\(/;
const CLOSERS = new Set(['}', ')']);

/** For each character, whether it sits inside a quoted span (quotes included); null when a quote never closes. */
function quoteMask(text) {
  const inside = new Array(text.length).fill(false);
  let open = '';
  for (let i = 0; i < text.length; i++) {
    const ch = text[i];
    if (open) {
      inside[i] = true;
      if (ch === open) open = '';
    } else if (ch === '"' || ch === "'") {
      open = ch;
      inside[i] = true;
    }
  }
  return open ? null : inside;
}

export function embeddedKitCall(segment, cwd) {
  const text = String(segment);
  if (ESCAPED_QUOTE.test(text)) return null;
  const inside = quoteMask(text);
  if (!inside) return null;
  for (const match of text.matchAll(CANDIDATE)) {
    const start = match.index + match[0].length;
    if (inside[match.index] || !kitLed(text.slice(start), cwd)) continue;
    let end = start;
    while (end < text.length && !(CLOSERS.has(text[end]) && !inside[end])) end++;
    return { head: text.slice(0, start), call: text.slice(start, end), rest: text.slice(end) };
  }
  return null;
}

export const assignsText = (segment) => {
  const found = STRING_ASSIGNMENT.exec(String(segment));
  return Boolean(found) && (found[1] === undefined || !RUNS_TEXT.test(found[1]));
};
