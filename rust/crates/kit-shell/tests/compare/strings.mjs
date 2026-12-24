// The string literals of a JavaScript source, read as text: the test files are never imported or run.

const ESCAPES = { n: '\n', t: '\t', r: '\r', b: '\b', f: '\f', v: '\v', 0: '\0' };
const REGEX_LEAD = /(?:^|[(,=:[!&|?{};+\-*%<>~^]|\breturn|=>)\s*$/;
const LOOK_BACK = 12;

function unescape(body) {
  return body.replace(/\\(u\{([0-9a-fA-F]+)\}|u([0-9a-fA-F]{4})|x([0-9a-fA-F]{2})|\r?\n|[\s\S])/g, (_, seq, point, four, two) => {
    const hex = point ?? four ?? two;
    if (hex) return String.fromCodePoint(parseInt(hex, 16));
    if (seq.endsWith('\n')) return '';
    return Object.hasOwn(ESCAPES, seq) ? ESCAPES[seq] : seq;
  });
}

function closing(source, from, quote) {
  for (let i = from; i < source.length; i++) {
    if (source[i] === '\\') i++;
    else if (source[i] === quote) return i;
    else if (source[i] === '\n' && quote !== '`') return -1;
  }
  return -1;
}

function regexEnd(source, from) {
  let inClass = false;
  for (let i = from; i < source.length && source[i] !== '\n'; i++) {
    if (source[i] === '\\') i++;
    else if (source[i] === '[') inClass = true;
    else if (source[i] === ']') inClass = false;
    else if (source[i] === '/' && !inClass) return i;
  }
  return from - 1;
}

export function literals(source) {
  const found = [];
  let skipped = 0;
  for (let i = 0; i < source.length; i++) {
    const ch = source[i];
    const next = source[i + 1];
    if (ch === '/' && next === '/') {
      const end = source.indexOf('\n', i);
      i = end < 0 ? source.length : end;
    } else if (ch === '/' && next === '*') {
      const end = source.indexOf('*/', i + 2);
      i = end < 0 ? source.length : end + 1;
    } else if (ch === '/' && REGEX_LEAD.test(source.slice(Math.max(0, i - LOOK_BACK), i))) {
      i = regexEnd(source, i + 1);
    } else if (ch === "'" || ch === '"' || ch === '`') {
      const end = closing(source, i + 1, ch);
      if (end < 0) continue;
      const body = source.slice(i + 1, end);
      const raw = source.slice(Math.max(0, i - 'String.raw'.length), i) === 'String.raw';
      if (ch === '`' && body.includes('${')) skipped++;
      else found.push(raw ? body : unescape(body));
      i = end;
    }
  }
  return { found, skipped };
}
