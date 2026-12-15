// heredoc-split.mjs — cuts the heredoc bodies an interpreter reads out of a shell line (KIT-T1967, KIT-T1970, KIT-T1971, KIT-T1973).
//   splitHeredocs(cmd, { shell }) -> { bare, expanded: [{ text, at }], heredocs: [{ body, quoted, targets }], codeAts, exact, pipedCode } | null
//   heredocs: every heredoc body of the line with the files its command writes (`> f`, `>> f`, `tee f`).
//   bare: the line without the body of each heredoc whose command is node or python and whose body is provenInert; every other
//   body stays in it. expanded: those bodies whose delimiter is unquoted (the shell runs their `$(...)`), `at` the segment index of
//   the line that opened them. codeAts: the segment index of each segment a heredoc, a here-string, a `<` redirect or a pipe feeds
//   when an interpreter word stands anywhere in it. exact: every interpreter mention of the line stands in such a segment; when it
//   does not (`sh -c "python -"`, a loop reading the pipe) the indexes miss code. pipedCode: a pipe feeds a segment that runs an
//   interpreter. null whenever a form is not read exactly (a lexer mark, a delimiter the lexer and the span reader disagree on, no
//   terminator).

import { lex } from './shell-lexer.mjs';
import { heredocDelimiter, terminates } from './shell-lexer-spans.mjs';
import { SHELL_CAPABLE } from './shell-capable-code.mjs';
import { provenInert } from './inert-code-body.mjs';

const INTERPRETER_NAME = String.raw`(?:node(?:js)?|python[\d.]*|pypy[\d.]*|py)(?:\.exe)?`;
const INTERPRETER = new RegExp(`^${INTERPRETER_NAME}$`, 'i');
export const INTERPRETER_MENTION = new RegExp(String.raw`(?<![\w.-])${INTERPRETER_NAME}(?![\w-])`, 'gi');
const NODE_LEAD = /^node/i;
const READ_ONLY_LEAD = /^(?:grep|egrep|fgrep|rg|ag|ack|pgrep|pkill|which|whereis|type|man|echo|printf)$/i;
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

/** The words of the segment that holds token `index`, redirect targets left out: its lead word and its count of interpreter words. */
function segmentWords(tokens, index) {
  let first = index;
  while (first > 0 && !['op', 'open', 'close'].includes(tokens[first - 1].kind)) first--;
  const values = [];
  for (let i = first; i < tokens.length && !BOUNDARY.has(tokens[i].kind); i++) {
    if (tokens[i].kind === 'word' && !tokens[i].redirect) values.push(tokens[i].value.replace(/.*[\\/]/, ''));
  }
  return { lead: values.find((value) => !ASSIGNMENT.test(value)) || '', interpreters: values.filter((value) => INTERPRETER.test(value)).length };
}

const newlineOp = (text, token) => token.kind === 'op' && text[token.start] === '\n';

/** The files the segment holding token `index` writes: every `>` / `>>` target and, behind a `tee`, every operand. */
function outputTargets(tokens, index) {
  let first = index;
  while (first > 0 && !['op', 'open', 'close'].includes(tokens[first - 1].kind)) first--;
  const targets = [];
  let tee = false;
  for (let i = first; i < tokens.length && !BOUNDARY.has(tokens[i].kind); i++) {
    const token = tokens[i];
    if (token.kind === 'redirect' && token.op.includes('>') && tokens[i + 1]?.kind === 'word') targets.push(tokens[i + 1].value);
    else if (token.kind === 'word' && !token.redirect) {
      if (/^tee$/i.test(token.value.replace(/.*[\\/]/, ''))) tee = true;
      else if (tee && !token.value.startsWith('-')) targets.push(token.value);
    }
  }
  return targets;
}
const readsStdin = (token) => token.kind === 'heredoc' || (token.kind === 'redirect' && token.op.includes('<'));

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
  const expanded = [];
  const heredocs = [];
  const fed = new Map();
  let pipedCode = false;
  const feeds = (index, at) => {
    const { lead, interpreters } = segmentWords(tokens, index);
    if (interpreters) fed.set(at, interpreters);
    return { lead, interpreters };
  };
  let resume = 0;
  for (const [index, token] of tokens.entries()) {
    if (token.start < resume) continue;
    if (token.kind === 'op' && token.op === PIPE && tokens[index + 1]) {
      const { lead, interpreters } = feeds(index + 1, opsBefore[index] + 1);
      if (interpreters && !READ_ONLY_LEAD.test(lead)) pipedCode = true;
    } else if (readsStdin(token)) {
      const { lead } = feeds(index, opsBefore[index]);
      if (token.kind === 'heredoc' && HEREDOC_OPS.has(token.op)) {
        const delimiter = heredocDelimiter(text, token.end - token.op.length);
        const word = tokens[index + 1];
        if (!delimiter || delimiter.escaped || word?.kind !== 'word' || !word.redirect || word.end !== delimiter.end || word.value !== delimiter.word) return null;
        pending.push({ ...delimiter, kind: INTERPRETER.test(lead) ? (NODE_LEAD.test(lead) ? 'node' : 'python') : '', at: opsBefore[index], targets: outputTargets(tokens, index) });
      }
    } else if (pending.length && newlineOp(text, token)) {
      let from = token.end;
      for (const heredoc of pending) {
        const found = bodyFrom(text, from, heredoc);
        if (!found) return null;
        const body = text.slice(from, found.end);
        heredocs.push({ body, quoted: heredoc.quoted, targets: heredoc.targets });
        if (heredoc.kind && !SHELL_CAPABLE.test(body) && provenInert(body, heredoc.kind)) {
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
  const recorded = [...fed.values()].reduce((sum, count) => sum + count, 0);
  const mentions = bare.match(INTERPRETER_MENTION)?.length ?? 0;
  const exact = recorded === mentions;
  return { bare, expanded, heredocs, codeAts: [...fed.keys()], exact, pipedCode: pipedCode || !exact };
}
