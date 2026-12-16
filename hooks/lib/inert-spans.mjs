// inert-spans.mjs — the quoted text of a bash line that feeds no interpreter (KIT-T1999).
//
//   INTERPRETER                 a command word's name (path dropped) that is node or python
//   READER                      a program that only reads its input and never runs it
//   inertSpans(text, { shell }) -> [[start, end)]: UTF-16 ranges whose `<`, `|` and interpreter names are text, not a feed
//   blankSpans(text, spans)     -> the text with each range blanked (same length)
//
// Proven from the lexer's words, never guessed: a line the lexer marks, and any PowerShell line, gives none. Two forms, each in a
// segment whose output goes nowhere or only through READER programs:
//   - each quoted argument of a kit verb (KIT_TOOL: `t`, `cap`, `q`, `gate-strictness`) typed bare as the segment's command
//     word: the verb stores the text and never runs it;
//   - the command word and the inline program of `python -c "<code>"` / `node -e "<code>"` led by the interpreter itself, when
//     nothing pipes or redirects into the segment and the code cannot reach a shell (SHELL_CAPABLE): the inline-code judge reads
//     that program (shell-write-scan.mjs), and a `<` or `|` inside it is an operator of its own language.
// A word holding a substitution (`$(`, a backtick, `<(`, `>(`) is shell code and never inert.

import { lex } from './shell-lexer.mjs';
import { KIT_TOOL } from './kit-led.mjs';
import { SHELL_CAPABLE } from './shell-capable-code.mjs';
import { RUNS_TEXT } from './prose-segments.mjs';
import { isNodeInlineFlag } from './node-args.mjs';

const INTERPRETER_NAME = String.raw`(?:node(?:js)?|python[\d.]*|pypy[\d.]*|py)(?:\.exe)?`;
export const INTERPRETER = new RegExp(`^${INTERPRETER_NAME}$`, 'i');
export const READER = /^(?:grep|egrep|fgrep|rg|ag|ack|cat|less|more|head|tail|wc|ls|stat|file|diff|cmp)$/i;
const INLINE_FLAG = /^(?:-c|-e|--eval|-p|--print)$/;
const NODE_LEAD = /^node/i;
const ASSIGNMENT = /^[A-Za-z_]\w*=/;
const QUOTE = /["']/;
const PIPE = /^\|&?$/;
const SEGMENT_END = new Set(['op', 'open', 'close']);
const POWERSHELL = 'powershell';

const nameOf = (token) => token.value.replace(/.*[\\/]/, '');
const plainWord = (token) => token.kind === 'word' && !token.redirect;
const runsShell = (token) => RUNS_TEXT.test(token.raw ?? '');
const isPipe = (token) => Boolean(token) && token.kind === 'op' && PIPE.test(token.op ?? '');

/** The line's segments: the tokens between operators, each with the operator before and after it. */
function segmentsOf(tokens) {
  const out = [];
  let current = { before: null, tokens: [] };
  for (const token of tokens) {
    if (!SEGMENT_END.has(token.kind)) { current.tokens.push(token); continue; }
    current.after = token;
    out.push(current);
    current = { before: token, tokens: [] };
  }
  out.push(current);
  return out;
}

/** The segment's words from its command word on, env assignments before it dropped. */
function commandWords(segment) {
  const words = segment.tokens.filter(plainWord);
  const at = words.findIndex((token) => !ASSIGNMENT.test(token.raw ?? ''));
  return at < 0 ? [] : words.slice(at);
}

/** True when the segment's output goes nowhere or only through READER programs, to the end of its pipeline. */
function outputRead(segments, index) {
  for (let i = index; isPipe(segments[i].after); i++) {
    const [lead] = segments[i + 1] ? commandWords(segments[i + 1]) : [];
    if (!lead || runsShell(lead) || !READER.test(nameOf(lead))) return false;
  }
  return true;
}

const kitProse = (words) => words.slice(1).filter((token) => QUOTE.test(token.raw ?? '') && !runsShell(token));

function inlineProgram(segment, words) {
  const [lead] = words;
  const fed = isPipe(segment.before) || segment.tokens.some((token) => token.kind === 'heredoc' || (token.kind === 'redirect' && token.op.includes('<')));
  if (fed || runsShell(lead) || !INTERPRETER.test(nameOf(lead))) return [];
  const node = NODE_LEAD.test(nameOf(lead));
  const flag = words.findIndex((token, i) => i > 0 && (INLINE_FLAG.test(token.value) || (node && isNodeInlineFlag(token.value))));
  const code = flag > 0 ? words[flag + 1] : null;
  if (!code || runsShell(code) || SHELL_CAPABLE.test(code.value)) return [];
  return [lead, code];
}

export function inertSpans(text, { shell = '' } = {}) {
  if (shell === POWERSHELL) return [];
  const { tokens, marks } = lex(String(text), { shell });
  if (marks.length) return [];
  const segments = segmentsOf(tokens);
  return segments.flatMap((segment, index) => {
    const words = commandWords(segment);
    if (!words.length || !outputRead(segments, index)) return [];
    const found = KIT_TOOL.test(words[0].raw ?? '') ? kitProse(words) : inlineProgram(segment, words);
    return found.map((token) => [token.start, token.end]);
  });
}

export const blankSpans = (text, spans) => spans.reduce((out, [from, to]) => out.slice(0, from) + ' '.repeat(to - from) + out.slice(to), String(text));
