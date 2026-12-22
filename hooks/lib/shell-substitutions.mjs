// shell-substitutions.mjs — the command and process substitutions a shell line runs, wherever they sit.
//
//   substitutionEnd(text, at, powershell) -> where the substitution (`$(...)`, or a backtick pair outside PowerShell)
//                                            that starts at `at` ends, or -1 when it cannot be read exactly
//   substitutions(text, { shell })        -> [{ start, end, body, quoted }] every outermost substitution the shell runs, in
//                                            text order: `$(...)` and backticks bare or inside double quotes, a process
//                                            substitution (`<(...)`, `>(...)`, outside PowerShell) bare only; none inside
//                                            single quotes or after an escape (`\$(` in bash, `` `$( `` in PowerShell);
//                                            quoted: it sits inside double quotes. The array's `unreadable` is true when the
//                                            line holds anything this reader does not fully model; a caller that must not
//                                            miss a substitution refuses the line. `unreadableAt` is the index of the first
//                                            unmodeled construct, -1 for none or for an open quote or stray parenthesis
//   substitutionBodies(text, { shell })   -> [body text] of those substitutions
//
// Closed by construction: the reader models only plain words, single and double quotes, backslash escapes (a backtick in
// PowerShell), nested `$(` and backticks, a simple `${name}`, and bare parentheses that balance. Anything else inside a
// substitution (a dollar-quoted `$'...'`, `$((` or `((` arithmetic, `$[`, a `${` with an operator, a `#` comment, a `<<`
// heredoc or here-string, a `case` or `[[` form, a PowerShell here-string or block comment) makes its end unreadable, so a
// construct the reader does not model can never be read as ended early. The outer text, with each substitution cut out, is read
// the same way, by the one check `unmodeledAt` below (its `#` rule is shell-lexer's, from shell-lexer-rules.mjs): an unmodeled
// construct, a quote left open, a stray parenthesis, or (PowerShell, or a shell not known) a typographic quote makes the line
// unreadable too.

import { PLAIN_HASH_LEAD, readsTypographicQuote, TYPOGRAPHIC_QUOTE } from './shell-lexer-rules.mjs';

const POWERSHELL = 'powershell';
const SINGLE = "'";
const DOUBLE = '"';
const OPENER_WIDTH = { '`': 1, $: 2 };
const PROCESS_OPENERS = new Set(['<', '>']);
const SIMPLE_PARAM = /^\$\{(?:[#!]?[A-Za-z_][A-Za-z0-9_]*|[0-9@*#?$!-])\}/;
const PARAM_WINDOW = 40;
const WORD_WINDOW = 6;
const simpleParam = (text, at) => SIMPLE_PARAM.test(text.slice(at, at + PARAM_WINDOW));
const WORD_START_BEFORE = /[\s;&|(]/;
const UNMODELED_WORD = /^(?:case|\[\[)(?![^\s;|&()])/;
const POWERSHELL_UNMODELED = /^(?:@['"]|<#)/;
const PLACEHOLDER = 'x';

const escapeOf = (powershell) => (powershell ? '`' : '\\');
const atWordStart = (text, i) => i === 0 || WORD_START_BEFORE.test(text[i - 1]);

// Index just past the backtick that closes the pair opened at `at`: the first one not escaped by a backslash; -1 when none.
function backtickEnd(text, at) {
  for (let i = at + 1; i < text.length; i++) {
    if (text[i] === '\\') i++;
    else if (text[i] === '`') return i + 1;
  }
  return -1;
}

// Index just past a `$` construct at `at` that this reader models; `at` itself for a plain `$`; -1 for one it does not.
function dollarEnd(text, at, powershell, inDouble) {
  const next = text[at + 1];
  if (next === '(') return text[at + 2] === '(' ? -1 : parenEnd(text, at + 2, powershell);
  if (next === '{') { const simple = SIMPLE_PARAM.exec(text.slice(at, at + PARAM_WINDOW)); return simple ? at + simple[0].length : -1; }
  if (next === '[' || (!inDouble && next === SINGLE)) return -1;
  return at;
}

// Index just past a substitution or `$` construct that starts at `at`; `at` itself when none does; -1 when unreadable.
function nestedEnd(text, at, powershell, inDouble = false) {
  if (text[at] === '`' && !powershell) return backtickEnd(text, at);
  return text[at] === '$' ? dollarEnd(text, at, powershell, inDouble) : at;
}

// Index just past the double quote that closes a string whose body starts at `from`; a `$` construct or backtick inside is read whole.
function doubleQuoteEnd(text, from, powershell) {
  for (let i = from; i < text.length; i++) {
    const ch = text[i];
    if (ch === escapeOf(powershell)) { i++; continue; }
    if (ch === DOUBLE) return i + 1;
    const end = nestedEnd(text, i, powershell, true);
    if (end === -1) return -1;
    if (end > i) i = end - 1;
  }
  return -1;
}

// The one check for a construct this reader does not model, used for a substitution's body and for the outer text alike: the text
// at `at`, outside any quote, starts a comment (a `#` not after a word character: shell-lexer's rule), a heredoc or here-string,
// arithmetic, a dollar-quoted string, a `case` or `[[` form, or (PowerShell) a here-string or block comment.
function unmodeledAt(text, at, powershell) {
  const ch = text[at];
  if (ch === '#') return at === 0 || !PLAIN_HASH_LEAD.test(text[at - 1]);
  if (ch === '<' && text[at + 1] === '<') return true;
  if (ch === '(' && text[at + 1] === '(') return true;
  if (ch === '$' && (text[at + 1] === SINGLE || text[at + 1] === '[') && !powershell) return true;
  if (ch === '$' && text[at + 1] === '{') return !simpleParam(text, at);
  if (!atWordStart(text, at)) return false;
  const rest = text.slice(at, at + WORD_WINDOW);
  return UNMODELED_WORD.test(rest) || (powershell && POWERSHELL_UNMODELED.test(rest));
}

// Index just past the `)` that closes a `(` already read, its body starting at `from`; -1 when the body never closes or holds a construct not modeled.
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
    if (unmodeledAt(text, i, powershell)) return -1;
    const end = nestedEnd(text, i, powershell);
    if (end === -1) return -1;
    if (end > i) { i = end - 1; continue; }
    if (ch === '(') depth++;
    else if (ch === ')' && --depth === 0) return i + 1;
  }
  return -1;
}

export function substitutionEnd(text, at, powershell) {
  if (text[at] !== '`' && !(text[at] === '$' && text[at + 1] === '(')) return -1;
  const end = nestedEnd(text, at, powershell);
  return end === at ? -1 : end;
}

const opensSubstitution = (source, i, powershell) => (source[i] === '`' && !powershell) || (source[i] === '$' && source[i + 1] === '(');

// Whether the outer text (each substitution already cut out) holds a quote left open or a parenthesis that does not balance.
function outerUnreadable(outer, powershell) {
  let depth = 0;
  for (let i = 0; i < outer.length; i++) {
    const ch = outer[i];
    if (ch === escapeOf(powershell)) { i++; continue; }
    if (ch === SINGLE) { i = outer.indexOf(SINGLE, i + 1); if (i === -1) return true; continue; }
    if (ch === DOUBLE) { const close = doubleQuoteEnd(outer, i + 1, powershell); if (close === -1) return true; i = close - 1; continue; }
    if (ch === '(') depth++;
    else if (ch === ')' && --depth < 0) return true;
  }
  return depth !== 0;
}

export function substitutions(text, { shell = '' } = {}) {
  const source = String(text || '');
  const powershell = shell === POWERSHELL;
  const found = [];
  let unreadableAt = readsTypographicQuote(shell) ? source.search(TYPOGRAPHIC_QUOTE) : -1;
  const stuck = (at) => { if (unreadableAt === -1) unreadableAt = at; };
  let quote = '';
  for (let i = 0; i < source.length; i++) {
    const ch = source[i];
    if (quote === SINGLE) { if (ch === SINGLE) quote = ''; continue; }
    if (ch === escapeOf(powershell)) { i++; continue; }
    if (ch === SINGLE && !quote) { quote = SINGLE; continue; }
    if (ch === DOUBLE) { quote = quote ? '' : DOUBLE; continue; }
    if (quote === DOUBLE && ch === '$' && source[i + 1] === '{' && !simpleParam(source, i)) { stuck(i); continue; }
    if (!quote && unmodeledAt(source, i, powershell)) { stuck(i); continue; }
    const fed = !quote && !powershell && PROCESS_OPENERS.has(ch) && source[i + 1] === '(';
    if (!fed && !opensSubstitution(source, i, powershell)) continue;
    const end = fed ? substitutionEnd(`$${source.slice(i + 1)}`, 0, powershell) : substitutionEnd(source, i, powershell);
    if (end === -1) { stuck(i); continue; }
    const stop = fed ? end + i : end;
    found.push({ start: i, end: stop, body: source.slice(i + (fed ? OPENER_WIDTH.$ : OPENER_WIDTH[ch]), stop - 1), quoted: quote === DOUBLE });
    i = stop - 1;
  }
  const outer = found.reduceRight((t, s) => `${t.slice(0, s.start)}${PLACEHOLDER}${t.slice(s.end)}`, source);
  found.unreadable = unreadableAt !== -1 || outerUnreadable(outer, powershell);
  found.unreadableAt = unreadableAt;
  return found;
}

export const substitutionBodies = (text, options) => substitutions(text, options).map((s) => s.body);
