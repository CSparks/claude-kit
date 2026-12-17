// shell-substitutions.mjs — the command and process substitutions a shell line runs, wherever they sit.
//
//   substitutionEnd(text, at, powershell) -> where the substitution (`$(...)`, balanced; a backtick pair outside
//                                            PowerShell) that starts at `at` ends, or -1
//   substitutions(text, { shell })        -> [{ start, end, body, quoted }] every outermost substitution the shell runs, in
//                                            text order: `$(...)` and backticks bare or inside double quotes, a process
//                                            substitution (`<(...)`, `>(...)`, outside PowerShell) bare only; none inside
//                                            single quotes or after an escape (`\$(` in bash, `` `$( `` in PowerShell);
//                                            quoted: it sits inside double quotes
//   substitutionBodies(text, { shell })   -> [body text] of those substitutions

const POWERSHELL = 'powershell';
const SINGLE = "'";
const DOUBLE = '"';
const OPENER_WIDTH = { '`': 1, $: 2 };
const PROCESS_OPENERS = new Set(['<', '>']);

export function substitutionEnd(text, at, powershell) {
  if (text[at] === '`' && !powershell) return text.indexOf('`', at + 1) + 1 || -1;
  if (text[at] !== '$' || text[at + 1] !== '(') return -1;
  let depth = 0;
  for (let i = at + 1; i < text.length; i++) {
    if (text[i] === '(') depth++;
    else if (text[i] === ')' && --depth === 0) return i + 1;
  }
  return -1;
}

export function substitutions(text, { shell = '' } = {}) {
  const source = String(text || '');
  const powershell = shell === POWERSHELL;
  const escape = powershell ? '`' : '\\';
  const found = [];
  let quote = '';
  for (let i = 0; i < source.length; i++) {
    const ch = source[i];
    if (quote === SINGLE) { if (ch === SINGLE) quote = ''; continue; }
    if (ch === escape) { i++; continue; }
    if (ch === SINGLE && !quote) { quote = SINGLE; continue; }
    if (ch === DOUBLE) { quote = quote ? '' : DOUBLE; continue; }
    const fed = !quote && !powershell && PROCESS_OPENERS.has(ch) && source[i + 1] === '(';
    const end = fed ? substitutionEnd(`$${source.slice(i + 1)}`, 0, powershell) + i : substitutionEnd(source, i, powershell);
    if (end < i) continue;
    found.push({ start: i, end, body: source.slice(i + (fed ? OPENER_WIDTH.$ : OPENER_WIDTH[ch]), end - 1), quoted: quote === DOUBLE });
    i = end - 1;
  }
  return found;
}

export const substitutionBodies = (text, options) => substitutions(text, options).map((s) => s.body);
