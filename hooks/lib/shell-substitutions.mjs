// shell-substitutions.mjs — the command and process substitutions a shell line runs, wherever they sit.
//
//   substitutionEnd(text, at, powershell) -> where the substitution (`$(...)`, or a backtick pair outside PowerShell)
//                                            that starts at `at` ends, or -1 when it cannot be read exactly: the end is
//                                            found reading quotes (single, double), escapes, nested `$(` and nested backticks,
//                                            so a quoted parenthesis does not close it; an unbalanced substitution or an
//                                            unclosed quote inside it is -1
//   substitutions(text, { shell })        -> [{ start, end, body, quoted }] every outermost substitution the shell runs, in
//                                            text order: `$(...)` and backticks bare or inside double quotes, a process
//                                            substitution (`<(...)`, `>(...)`, outside PowerShell) bare only; none inside
//                                            single quotes or after an escape (`\$(` in bash, `` `$( `` in PowerShell);
//                                            quoted: it sits inside double quotes. The array's `unreadable` is true when a
//                                            substitution opened that cannot be read exactly: a caller that must not miss one
//                                            refuses the line
//   substitutionBodies(text, { shell })   -> [body text] of those substitutions

const POWERSHELL = 'powershell';
const SINGLE = "'";
const DOUBLE = '"';
const OPENER_WIDTH = { '`': 1, $: 2 };
const PROCESS_OPENERS = new Set(['<', '>']);

const escapeOf = (powershell) => (powershell ? '`' : '\\');

// Index just past the backtick that closes the pair opened at `at`: the first one not escaped by a backslash; -1 when none.
function backtickEnd(text, at) {
  for (let i = at + 1; i < text.length; i++) {
    if (text[i] === '\\') i++;
    else if (text[i] === '`') return i + 1;
  }
  return -1;
}

// Index just past the double quote that closes a string whose body starts at `from`; a `$(` or backtick inside is read whole.
function doubleQuoteEnd(text, from, powershell) {
  for (let i = from; i < text.length; i++) {
    const ch = text[i];
    if (ch === escapeOf(powershell)) { i++; continue; }
    if (ch === DOUBLE) return i + 1;
    const end = nestedEnd(text, i, powershell);
    if (end === -1) return -1;
    if (end > i) i = end - 1;
  }
  return -1;
}

// Index just past a `$(` or backtick substitution that starts at `at`; `at` itself when none starts there; -1 when unreadable.
function nestedEnd(text, at, powershell) {
  if (text[at] === '`' && !powershell) return backtickEnd(text, at);
  if (text[at] === '$' && text[at + 1] === '(') return parenEnd(text, at + 2, powershell);
  return at;
}

// Index just past the `)` that closes a `(` already read, its body starting at `from`; -1 when the body never closes.
function parenEnd(text, from, powershell) {
  let depth = 1;
  for (let i = from; i < text.length; i++) {
    const ch = text[i];
    if (ch === escapeOf(powershell)) { i++; continue; }
    if (ch === SINGLE) {
      const close = text.indexOf(SINGLE, i + 1);
      if (close === -1) return -1;
      i = close;
      continue;
    }
    if (ch === DOUBLE) {
      const close = doubleQuoteEnd(text, i + 1, powershell);
      if (close === -1) return -1;
      i = close - 1;
      continue;
    }
    const end = nestedEnd(text, i, powershell);
    if (end === -1) return -1;
    if (end > i) { i = end - 1; continue; }
    if (ch === '(') depth++;
    else if (ch === ')' && --depth === 0) return i + 1;
  }
  return -1;
}

export function substitutionEnd(text, at, powershell) {
  const end = nestedEnd(text, at, powershell);
  return end === at ? -1 : end;
}

const opensSubstitution = (source, i, powershell) => (source[i] === '`' && !powershell) || (source[i] === '$' && source[i + 1] === '(');

export function substitutions(text, { shell = '' } = {}) {
  const source = String(text || '');
  const powershell = shell === POWERSHELL;
  const found = [];
  found.unreadable = false;
  let quote = '';
  for (let i = 0; i < source.length; i++) {
    const ch = source[i];
    if (quote === SINGLE) { if (ch === SINGLE) quote = ''; continue; }
    if (ch === escapeOf(powershell)) { i++; continue; }
    if (ch === SINGLE && !quote) { quote = SINGLE; continue; }
    if (ch === DOUBLE) { quote = quote ? '' : DOUBLE; continue; }
    const fed = !quote && !powershell && PROCESS_OPENERS.has(ch) && source[i + 1] === '(';
    if (!fed && !opensSubstitution(source, i, powershell)) continue;
    const end = fed ? substitutionEnd(`$${source.slice(i + 1)}`, 0, powershell) : substitutionEnd(source, i, powershell);
    if (end === -1) { found.unreadable = true; continue; }
    const stop = fed ? end + i : end;
    found.push({ start: i, end: stop, body: source.slice(i + (fed ? OPENER_WIDTH.$ : OPENER_WIDTH[ch]), stop - 1), quoted: quote === DOUBLE });
    i = stop - 1;
  }
  return found;
}

export const substitutionBodies = (text, options) => substitutions(text, options).map((s) => s.body);
