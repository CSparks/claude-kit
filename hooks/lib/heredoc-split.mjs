// heredoc-split.mjs — cuts the heredoc bodies an interpreter reads out of a shell line (KIT-T1967, KIT-T1970).
//   splitHeredocs(cmd, { shell }) -> { bare, expanded: [{ text, at }], codeAts } | null
//   bare: the line without the body of each heredoc whose command is node or python; every other body stays in it. expanded: those
//   bodies whose delimiter is unquoted (the shell runs their `$(...)`), `at` the segment index of the line that opened them;
//   codeAts: that index for each cut body. null whenever a form is not read exactly (a lexer mark, a delimiter the lexer and the
//   span reader disagree on, no terminator).

import { lex } from './shell-lexer.mjs';
import { heredocDelimiter, terminates } from './shell-lexer-spans.mjs';

const INTERPRETER = /^(?:node|python3?|py)(?:\.exe)?$/i;
const ASSIGNMENT = /^[A-Za-z_]\w*=/;
const ARITHMETIC_INDEX = '$[';
const HEREDOC_OPS = new Set(['<<', '<<-']);

/** The body lines that follow `from` up to the terminator line, or null when none ends them: { end, next } (the body is [from, end)). */
function bodyFrom(text, from, heredoc) {
  let at = from;
  while (at < text.length) {
    const lineEnd = text.indexOf('\n', at);
    const next = lineEnd < 0 ? text.length : lineEnd + 1;
    if (terminates(text.slice(at, lineEnd < 0 ? text.length : lineEnd), heredoc)) return { end: at, next };
    at = next;
  }
  return null;
}

/** The command word of the segment holding token `index`: the first word past env assignments and redirect targets. */
function commandOf(tokens, index) {
  let first = index;
  while (first > 0 && !['op', 'open', 'close'].includes(tokens[first - 1].kind)) first--;
  const word = tokens.slice(first, index).find((t) => t.kind === 'word' && !t.redirect && !ASSIGNMENT.test(t.value));
  return word ? word.value.replace(/.*[\\/]/, '') : '';
}

const newlineOp = (text, token) => token.kind === 'op' && text[token.start] === '\n';

export function splitHeredocs(cmd, { shell = '' } = {}) {
  const text = String(cmd);
  if (text.includes(ARITHMETIC_INDEX)) return null;
  const { tokens, marks } = lex(text, { shell });
  if (marks.length) return null;
  let pending = [];
  const cuts = [];
  const codeAt = [];
  const expanded = [];
  let resume = 0;
  for (const [index, token] of tokens.entries()) {
    if (token.start < resume) continue;
    if (token.kind === 'heredoc' && HEREDOC_OPS.has(token.op)) {
      const delimiter = heredocDelimiter(text, token.end - token.op.length);
      const word = tokens[index + 1];
      if (!delimiter || delimiter.escaped || word?.kind !== 'word' || !word.redirect || word.end !== delimiter.end || word.value !== delimiter.word) return null;
      const at = tokens.slice(0, index).filter((t) => t.kind === 'op').length;
      pending.push({ ...delimiter, interpreter: INTERPRETER.test(commandOf(tokens, index)), at });
    } else if (pending.length && newlineOp(text, token)) {
      let from = token.end;
      for (const heredoc of pending) {
        const found = bodyFrom(text, from, heredoc);
        if (!found) return null;
        if (heredoc.interpreter) {
          cuts.push([from, found.next]);
          codeAt.push(heredoc.at);
          if (!heredoc.quoted) expanded.push({ text: text.slice(from, found.end), at: heredoc.at });
        }
        from = found.next;
      }
      resume = from;
      pending = [];
    }
  }
  if (pending.length) return null;
  const bare = cuts.reduceRight((rest, [from, to]) => rest.slice(0, from) + rest.slice(to), text);
  return { bare, expanded, codeAts: codeAt };
}
