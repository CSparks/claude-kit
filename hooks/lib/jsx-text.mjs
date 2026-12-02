// jsx-text.mjs — the rendered text of JSX is copy, not code.
//
//   blankJsxText(source) -> string
//     `source` with every JSX text child (the characters between a tag and the next tag or `{`) replaced by spaces, newlines and length
//     kept. Expressions in `{...}`, attributes and every character outside a JSX element are left as they are, so a numeric literal
//     in code is still seen. An element that never closes, or a `<` that is no element start (a comparison, a generic call), is left
//     whole. Meant for .jsx and .tsx, run before the string/comment blanking so an apostrophe in the copy opens no string.

const JSX_AFTER = /[(,=:?&|{[;>]/;
const JSX_AFTER_WORD = new Set(['return', 'default', 'yield', 'else']);
const IDENTIFIER_START = /[A-Za-z_$]/;

export function blankJsxText(source) {
  const src = String(source);
  const n = src.length;
  const ranges = [];

  const closeOf = (from) => { const end = src.indexOf('>', from); return end < 0 ? -1 : end + 1; };
  const skipLine = (i) => { const end = src.indexOf('\n', i); return end < 0 ? n : end; };
  const skipBlockComment = (i) => { const end = src.indexOf('*/', i + 2); return end < 0 ? n : end + 2; };

  function skipString(i) {
    const quote = src[i];
    let j = i + 1;
    while (j < n && src[j] !== quote) {
      if (src[j] === '\\') j += 2;
      else if (quote === '`' && src[j] === '$' && src[j + 1] === '{') j = code(j + 2, true);
      else j++;
    }
    return j + 1;
  }

  // Walks code from `i`; braced: `i` is just past a `{`, and the index just past its matching `}` is returned.
  function code(i, braced) {
    let depth = 0;
    let prev = '';
    let word = '';
    while (i < n) {
      const c = src[i];
      if (c === '"' || c === "'" || c === '`') { i = skipString(i); prev = c; word = ''; continue; }
      if (c === '/' && src[i + 1] === '/') { i = skipLine(i); continue; }
      if (c === '/' && src[i + 1] === '*') { i = skipBlockComment(i); continue; }
      if (c === '}' && braced && depth === 0) return i + 1;
      if (c === '{') depth++;
      else if (c === '}') depth--;
      else if (c === '<' && startsElement(i, prev, word)) {
        const mark = ranges.length;
        const end = element(i);
        if (end >= 0) { i = end; prev = ')'; word = ''; continue; }
        ranges.length = mark;
      }
      if (!/\s/.test(c)) prev = c;
      if (IDENTIFIER_START.test(c) || (word && /\w/.test(c))) word += c;
      else if (!/\s/.test(c)) word = '';
      i++;
    }
    return i;
  }

  const startsElement = (i, prev, word) => /[A-Za-z>]/.test(src[i + 1] || '') && (prev === '' || JSX_AFTER.test(prev) || JSX_AFTER_WORD.has(word));

  // The index just past the element that opens at `i`, or -1 when it never closes; its text ranges are pushed on `ranges`.
  function element(i) {
    let j = i + 1;
    while (j < n && src[j] !== '>') {
      const c = src[j];
      if (c === '/' && src[j + 1] === '>') return j + 2;
      if (c === '{') j = code(j + 1, true);
      else if (c === '"' || c === "'" || c === '`') j = skipString(j);
      else j++;
    }
    if (j >= n) return -1;
    j++;
    let textStart = j;
    while (j < n) {
      if (src[j] === '{') {
        ranges.push([textStart, j]);
        j = code(j + 1, true);
        textStart = j;
      } else if (src[j] === '<') {
        ranges.push([textStart, j]);
        if (src[j + 1] === '/') return closeOf(j);
        const end = element(j);
        if (end < 0) return -1;
        j = end;
        textStart = j;
      } else j++;
    }
    return -1;
  }

  code(0, false);
  const out = src.split('');
  for (const [from, to] of ranges) for (let k = from; k < to; k++) if (out[k] !== '\n' && out[k] !== '\r') out[k] = ' ';
  return out.join('');
}
