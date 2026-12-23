// inert-spans.mjs — the quoted text of a bash line that feeds no interpreter (KIT-T1999).
//
//   INTERPRETER                 a command word's name (path dropped) that is node or python
//   READER                      a program that only reads its input and never runs it
//   inertSpans(text, { shell }) -> [[start, end)]: UTF-16 ranges whose `<`, `|` and interpreter names are text, not a feed
//   kitProseSpans(text, { shell }) -> the same, for the kit-verb form below only (a hook name in a note is no hook run)
//   blankSpans(text, spans)     -> the text with each range blanked (same length)
//
// Proven from the lexer's words, never guessed: a line the lexer marks, and any PowerShell line, gives none. Three forms, each in a
// segment whose output goes nowhere or only through READER programs (and `cut`):
//   - each quoted argument of a kit verb (KIT_TOOL: `t`, `cap`, `q`, `gate-strictness`) typed bare as the segment's command
//     word: the verb stores the text and never runs it;
//   - the command word and the inline program of `python -c "<code>"` / `node -e "<code>"` led by the interpreter itself, when
//     nothing pipes or redirects into the segment and the code cannot reach a shell (SHELL_CAPABLE): the inline-code judge reads
//     that program (shell-write-scan.mjs), and a `<` or `|` inside it is an operator of its own language;
//   - the interpreter word and the script file of `node a.mjs` / `python a.py`, alone, after a loop's `do`, or behind `timeout
//     <duration>`, with at most bare no-argument flags (`--no-warnings`, `--test`, `-I`) between them, on a line where nothing is fed at all:
//     every pipe ends in a reader, and no heredoc, `<` redirect, group or substitution stands in it. The script's own code is a
//     file the line does not write; the mention is no stdin feed to read (KIT-T2003, KIT-T2004).
// A word holding a substitution (`$(`, a backtick, `<(`, `>(`) is shell code and never inert.

import { lex } from './shell-lexer.mjs';
import { REASON } from './shell-lexer-rules.mjs';
import { KIT_TOOL } from './kit-led.mjs';
import { SHELL_CAPABLE } from './shell-capable-code.mjs';
import { RUNS_TEXT } from './prose-segments.mjs';
import { isNodeInlineFlag } from './node-args.mjs';

const INTERPRETER_NAME = String.raw`(?:node(?:js)?|python[\d.]*|pypy[\d.]*|py)(?:\.exe)?`;
export const INTERPRETER = new RegExp(`^${INTERPRETER_NAME}$`, 'i');
export const READER = /^(?:grep|egrep|fgrep|rg|ag|ack|cat|less|more|head|tail|wc|ls|stat|file|diff|cmp)$/i;
const PIPE_FILTER = /^cut$/i;
const PLAIN_ARGUMENT = /^[\w.\/=:+,%@~*?${}-]*$/;
const SCRIPT_FILE = /\.(?:[cm]?js|pyw?)$/i;
const SCRIPT_START = /^[^$`-]/;
const NODE_FLAG = /^--(?:no-warnings|no-deprecation|trace-warnings|enable-source-maps|test)$/;
const PYTHON_FLAG = /^-[BIuOEsSq]+$/;
const LOOP_LEAD = /^(?:do|then|else)$/i;
const TIMEOUT = /^timeout$/i;
const DURATION = /^\d+(?:\.\d+)?[smhd]?$/;
const FEED_KINDS = new Set(['heredoc', 'open', 'close']);
const INLINE_FLAG = /^(?:-c|-e|--eval|-p|--print)$/;
const NODE_LEAD = /^node/i;
const ASSIGNMENT = /^[A-Za-z_]\w*=/;
const QUOTE = /["']/;
const PIPE = /^\|&?$/;
const SEGMENT_END = new Set(['op', 'open', 'close']);
const POWERSHELL = 'powershell';
const SUBSTITUTION = /\$\(|`|<\(|>\(/;
const SINGLE_QUOTED = /^'[^']*'$/;

const nameOf = (token) => token.value.replace(/.*[\\/]/, '');
const plainWord = (token) => token.kind === 'word' && !token.redirect;
const runsShell = (token) => RUNS_TEXT.test(token.raw ?? '');
export const isPipe = (token) => Boolean(token) && token.kind === 'op' && PIPE.test(token.op ?? '');

/** The line's segments: the tokens between operators, each with the operator before and after it. */
export function segmentsOf(tokens) {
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
export function commandWords(segment) {
  const words = segment.tokens.filter(plainWord);
  const at = words.findIndex((token) => !ASSIGNMENT.test(token.raw ?? ''));
  return at < 0 ? [] : words.slice(at);
}

const readsOnly = (lead) => Boolean(lead) && !runsShell(lead) && (READER.test(nameOf(lead)) || PIPE_FILTER.test(nameOf(lead)));

/** True when the segment's output goes nowhere or only through READER programs, to the end of its pipeline. */
function outputRead(segments, index) {
  for (let i = index; isPipe(segments[i].after); i++) {
    if (!readsOnly(segments[i + 1] ? commandWords(segments[i + 1])[0] : null)) return false;
  }
  return true;
}

/** True when nothing in the line is fed: every pipe ends in a reader; no heredoc, `<` redirect, group or substitution stands in it. */
const feedsNothing = (tokens, segments) => !tokens.some((token) => FEED_KINDS.has(token.kind) || (token.kind === 'redirect' && token.op.includes('<')))
  && segments.every((segment) => !isPipe(segment.before) || readsOnly(commandWords(segment)[0]));

/**
 * True when a bash line is read exactly and nothing in it is fed but readers: no heredoc, `<` redirect or substitution,
 * and every pipe leads to a READER program or `cut`. A subshell group may stand in it.
 */
export function pipesOnlyIntoReaders(text, { shell = '' } = {}) {
  if (shell !== 'bash' || SUBSTITUTION.test(text)) return false;
  const { tokens, marks } = lex(String(text), { shell });
  if (marks.length || tokens.some((token) => token.kind === 'heredoc' || (token.kind === 'redirect' && token.op.includes('<')))) return false;
  return segmentsOf(tokens).every((segment) => !isPipe(segment.before) || readsOnly(commandWords(segment)[0]));
}

/**
 * The interpreter word and the script file of a segment that runs one: after a loop's `do`, alone or behind `timeout <duration>`,
 * with only bare no-argument flags (NODE_FLAG, PYTHON_FLAG) between them. The script word is a file name that no variable, flag or
 * stdin dash can stand in for.
 */
function scriptRun(words) {
  const body = LOOP_LEAD.test(words[0].value) ? words.slice(1) : words;
  const skip = body[0] && TIMEOUT.test(nameOf(body[0])) && DURATION.test(body[1]?.value ?? '') ? 2 : 0;
  const [lead, ...rest] = body.slice(skip);
  if (!lead || words.some(runsShell) || !INTERPRETER.test(nameOf(lead))) return [];
  const bare = NODE_LEAD.test(nameOf(lead)) ? NODE_FLAG : PYTHON_FLAG;
  const script = rest.find((token) => !bare.test(token.value));
  if (!script || !SCRIPT_FILE.test(script.value) || !SCRIPT_START.test(script.value)) return [];
  return [lead, script];
}

const kitProse = (words) => words.slice(1).filter((token) => QUOTE.test(token.raw ?? '') && !runsShell(token));

// Bash expands nothing in a word that is one single-quoted span, so `<(` or a backtick there is the program's own text.
const runsAsShell = (token, shell) => runsShell(token) && !(shell === 'bash' && SINGLE_QUOTED.test(token.raw ?? ''));

function inlineProgram(segment, words, shell) {
  const [lead] = words;
  const fed = isPipe(segment.before) || segment.tokens.some((token) => token.kind === 'heredoc' || (token.kind === 'redirect' && token.op.includes('<')));
  if (fed || runsShell(lead) || !INTERPRETER.test(nameOf(lead))) return [];
  const node = NODE_LEAD.test(nameOf(lead));
  const flag = words.findIndex((token, i) => i > 0 && (INLINE_FLAG.test(token.value) || (node && isNodeInlineFlag(token.value))));
  const code = flag > 0 ? words[flag + 1] : null;
  if (!code || runsAsShell(code, shell) || SHELL_CAPABLE.test(code.value)) return [];
  return [lead, code];
}

/**
 * True when the `$(` at `at` opens a plain reader command inside double quotes: a READER program first, then words of name
 * characters and single-quoted text only, closed by its first `)`. No pipe, redirect, second quote, parenthesis, backtick, escape,
 * semicolon or variable lead can stand in it, so the substitution feeds nothing and runs only a reader.
 */
function plainReader(src, at) {
  if (!src.startsWith('$(', at)) return false;
  const close = src.indexOf(')', at);
  if (close < 0) return false;
  const body = src.slice(at + 2, close);
  if (/[\r\n]/.test(body) || (body.match(/'/g) ?? []).length % 2) return false;
  const [lead, ...args] = body.replace(/'[^']*'/g, 'q').trim().split(/\s+/);
  return READER.test(lead) && args.every((word) => PLAIN_ARGUMENT.test(word));
}

/** True when every mark is a substitution inside double quotes whose body is a plain reader command (plainReader). */
export const readableMarks = (src, marks) => marks.every((mark) => mark.reason === REASON.quotedSubstitution && plainReader(src, mark.at));

// The spans `pick(segment, words, unfed)` names, in each segment whose output goes nowhere or only through readers.
function lineSpans(text, shell, pick) {
  if (shell === POWERSHELL) return [];
  const { tokens, marks } = lex(String(text), { shell });
  if (!readableMarks(String(text), marks)) return [];
  const segments = segmentsOf(tokens);
  const unfed = feedsNothing(tokens, segments);
  return segments.flatMap((segment, index) => {
    const words = commandWords(segment);
    if (!words.length || !outputRead(segments, index)) return [];
    return pick(segment, words, unfed).map((token) => [token.start, token.end]);
  });
}

const kitLed = (words) => KIT_TOOL.test(words[0].raw ?? '');

export const inertSpans = (text, { shell = '' } = {}) => lineSpans(text, shell, (segment, words, unfed) => (kitLed(words)
  ? kitProse(words)
  : [...inlineProgram(segment, words, shell), ...(unfed ? scriptRun(words) : [])]));

/** Only the first form: the quoted arguments of a kit verb, text the verb stores and never runs. */
export const kitProseSpans = (text, { shell = '' } = {}) => lineSpans(text, shell, (segment, words) => (kitLed(words) ? kitProse(words) : []));

export const blankSpans = (text, spans) => spans.reduce((out, [from, to]) => out.slice(0, from) + ' '.repeat(to - from) + out.slice(to), String(text));
