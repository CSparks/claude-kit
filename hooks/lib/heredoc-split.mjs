// heredoc-split.mjs — cuts the heredoc bodies an interpreter reads out of a shell line (KIT-T1967, KIT-T1970, KIT-T1971).
//   splitHeredocs(cmd, { shell }) -> { bare, expanded: [{ text, at }], codeAts, exact } | null
//   bare: the line without the body of each heredoc whose command is node or python and whose code cannot reach a shell; every
//   other body stays in it. expanded: those bodies whose delimiter is unquoted (the shell runs their `$(...)`), `at` the segment
//   index of the line that opened them. codeAts: the segment index of each interpreter a heredoc or a pipe feeds. exact: false when
//   a heredoc or pipe feeds a segment that holds an interpreter word without leading with it (`sudo python -`): the indexes then
//   miss it. null whenever a form is not read exactly (a lexer mark, a delimiter the lexer and the span reader disagree on, no
//   terminator).

import { lex } from './shell-lexer.mjs';
import { heredocDelimiter, terminates } from './shell-lexer-spans.mjs';
import { SHELL_CAPABLE } from './shell-capable-code.mjs';

const INTERPRETER = /^(?:node|python3?|py)(?:\.exe)?$/i;
const ASSIGNMENT = /^[A-Za-z_]\w*=/;
const ARITHMETIC_INDEX = '$[';
const HEREDOC_OPS = new Set(['<<', '<<-']);
const PIPE = '|';
const BOUNDARY = new Set(['op', 'close']);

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

/** The words of the segment that holds token `index`, its redirect targets left out, as { lead, interpreterWord }. */
function segmentWords(tokens, index) {
  let first = index;
  while (first > 0 && !['op', 'open', 'close'].includes(tokens[first - 1].kind)) first--;
  const values = [];
  for (let i = first; i < tokens.length && !BOUNDARY.has(tokens[i].kind); i++) {
    if (tokens[i].kind === 'word' && !tokens[i].redirect) values.push(tokens[i].value.replace(/.*[\\/]/, ''));
  }
  const lead = values.find((value) => !ASSIGNMENT.test(value)) || '';
  return { lead, interpreterWord: values.some((value) => INTERPRETER.test(value)) };
}

const newlineOp = (text, token) => token.kind === 'op' && text[token.start] === '\n';

export function splitHeredocs(cmd, { shell = '' } = {}) {
  const text = String(cmd);
  if (text.includes(ARITHMETIC_INDEX)) return null;
  const { tokens, marks } = lex(text, { shell });
  if (marks.length) return null;
  const opsBefore = [];
  let ops = 0;
  for (const token of tokens) { opsBefore.push(ops); if (token.kind === 'op') ops++; }
  let pending = [];
  const cuts = [];
  const codeAt = [];
  const expanded = [];
  let exact = true;
  const feeds = (index, at) => {
    const { lead, interpreterWord } = segmentWords(tokens, index);
    if (INTERPRETER.test(lead)) codeAt.push(at);
    else if (interpreterWord) exact = false;
    return INTERPRETER.test(lead);
  };
  let resume = 0;
  for (const [index, token] of tokens.entries()) {
    if (token.start < resume) continue;
    if (token.kind === 'op' && token.op === PIPE && tokens[index + 1]) {
      feeds(index + 1, opsBefore[index] + 1);
    } else if (token.kind === 'heredoc' && HEREDOC_OPS.has(token.op)) {
      const delimiter = heredocDelimiter(text, token.end - token.op.length);
      const word = tokens[index + 1];
      if (!delimiter || delimiter.escaped || word?.kind !== 'word' || !word.redirect || word.end !== delimiter.end || word.value !== delimiter.word) return null;
      const at = opsBefore[index];
      pending.push({ ...delimiter, interpreter: feeds(index, at), at });
    } else if (pending.length && newlineOp(text, token)) {
      let from = token.end;
      for (const heredoc of pending) {
        const found = bodyFrom(text, from, heredoc);
        if (!found) return null;
        const body = text.slice(from, found.end);
        if (heredoc.interpreter && !SHELL_CAPABLE.test(body)) {
          cuts.push([from, found.next]);
          if (!heredoc.quoted) expanded.push({ text: body, at: heredoc.at });
        }
        from = found.next;
      }
      resume = from;
      pending = [];
    }
  }
  if (pending.length) return null;
  const bare = cuts.reduceRight((rest, [from, to]) => rest.slice(0, from) + rest.slice(to), text);
  return { bare, expanded, codeAts: codeAt, exact };
}
