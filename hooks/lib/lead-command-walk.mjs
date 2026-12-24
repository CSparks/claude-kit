// lead-command-walk.mjs — finds the commands a gate cares about wherever a shell would run them: led past wrappers and
// grouping words, and inside a command another command runs (patch-apply.mjs, git-discards.mjs).
//
//   leadCommandHits(text, ctx, { isLead, hitsOf }, depth) -> [hit]
//     text:    one segment's text
//     ctx:     the caller's context, passed to hitsOf with `text`, `lead` (the words before the command: wrappers, env
//              assignments) and, inside a nested command, that command's `shell`
//     isLead(name, restWords) -> boolean       the command the caller looks for
//     hitsOf(words, ctx) -> [hit]              the hits of the command found; `words` start at the command word
//   nestedSegments(text, shell) -> [{ text, after, shell }]   every segment of the command and of each command text it runs
//   withoutRedirects(text) -> string          the segment text without its redirections (`< f`, `<<'EOF'`, `> f`)
//   commandRuns(text, shell) -> [{ text, shell }]   the command texts one segment runs from its operands and substitutions
//   cleaned(words) -> string[]                 the words without grouping characters, empty ones dropped; a variable keeps its `$`
//   commandTokens(text) -> string[]            the quote-aware tokens (quotes kept) without redirections; a `>` inside a quoted string stays
//   groupBodies(text, shell) -> string[]       the text inside every unquoted parenthesis pair of a segment
//
// A command another command runs is split into segments and judged by the same rules: the string a shell takes
// (`bash -c "..."`, `sh -lc`, `pwsh -Command`, `eval`, `su -c`), the clauses of `find -exec|-execdir|-ok|-okdir`, the remote
// command of `ssh`, the string of a `trap`, and every `$(...)`, backtick and `<(...)` substitution, to MAX_NESTING levels.

import { commandName, leadIndex } from './command-lead.mjs';
import { runnerTexts } from './runner-texts.mjs';
import { segments, shellArgs, shellTokens } from './shell-segments.mjs';
import { backtickSpan } from './backtick-span.mjs';
import { lex } from './shell-lexer.mjs';
import { unreadSpan } from './substitution-unread.mjs';

export const MAX_NESTING = 4;
const QUOTE_START = /^["']/;
const QUOTE_CHAR = /["']/;
const REDIRECT_TOKEN = /^\d*[<>]{1,2}&?(.*)$/;
const GROUP_START = /^(?:\$\(|[({`])+/;
const GROUP_END = ')}`';
const GROUP_END_KEEPING_BRACE = ')`';
const PARAMETER_OPEN = '${';
const ESCAPED_DOLLAR = '\\$';
const TAIL_PREFIX = /(?:\.\w+|[\s){}]|(?:then|do|else)(?=\s))*/y;
const BLANK = /\s/;
const TAIL_END = ' \t\r\n)}';
const PART_OPEN = ' \t\r\n(';
const PART_CLOSE = ' \t\r\n)';
const PARTS_BUDGET = 1_000_000;
const WORD_GOES_ON = /[\\/.,:=+@%_-]/;
const REDIRECTION_OR_QUOTED =/("[^"]*"|'[^']*')|\d*[<>]{1,2}&?\s*(?:"[^"]*"|'[^']*'|[^\s|;&]+)/g;

export const withoutRedirects = (text) => String(text).replace(REDIRECTION_OR_QUOTED, (_, quoted) => quoted ?? ' ');

// The cuts walk the string once: an end-anchored pattern retries a long run of closers from every position of it.
function trimEnd(text, drop) {
  let end = text.length;
  while (end && drop.includes(text[end - 1])) end--;
  return text.slice(0, end);
}

function trimStart(text, drop) {
  let start = 0;
  while (start < text.length && drop.includes(text[start])) start++;
  return text.slice(start);
}

// A variable (`$S`, `${S}`) keeps its `$`: only a grouping `$(`, `(`, `{` or backtick and the closers after a word are cut.
const groupEnd = (word) => trimEnd(word, word.includes(PARAMETER_OPEN) ? GROUP_END_KEEPING_BRACE : GROUP_END);
const cleanWord = (word) => (QUOTE_START.test(word) ? word : groupEnd(word.replace(GROUP_START, '')));
export const cleaned = (words) => words.map(cleanWord).filter(Boolean);

/** The segment's quote-aware tokens without its redirections (`< f`, `<<'EOF'`, `2>&1`): a quoted `<` stays in its token. */
export function commandTokens(text) {
  const tokens = shellTokens(text);
  const kept = [];
  for (let i = 0; i < tokens.length; i++) {
    const redirect = REDIRECT_TOKEN.exec(tokens[i]);
    if (!redirect) kept.push(tokens[i]);
    else if (!redirect[1]) i++;
  }
  return kept;
}

/** The command strings a shell word list's lead command runs from its operands (runnerTexts), each with the shell it is written for. */
function runnerCommands(tokens, shellName) {
  const at = leadIndex(tokens, (name, rest) => runnerTexts(name, rest, { shell: shellName }).length > 0);
  return at < 0 ? [] : runnerTexts(commandName(tokens[at]), tokens.slice(at + 1), { shell: shellName });
}

/** The index of the `)` closing the parenthesis opened before `from`, quotes respected; the end of `text` when it never closes. */
function closingParen(text, from, escapes) {
  let depth = 1;
  let quote = '';
  for (let i = from; i < text.length; i++) {
    const ch = text[i];
    if (escapes && ch === '\\' && quote !== "'") i++;
    else if (quote) quote = ch === quote ? '' : quote;
    else if (QUOTE_CHAR.test(ch)) quote = ch;
    else if (ch === '(') depth++;
    else if (ch === ')' && --depth === 0) return unreadSpan(text.slice(from, i)) ? text.length : i;
  }
  return text.length;
}

/**
 * The command text inside every `$(...)`, `<(...)`, `>(...)` and backtick pair of `text` that a shell runs: none in a
 * single-quoted span or behind an escape. PowerShell has `$(...)` only. An unclosed one runs to the end; `$((1 + 2))` yields a harmless `(1 + 2)`.
 */
export function substitutions(text, shellName) {
  const bash = shellName !== 'powershell';
  const found = [];
  let quote = '';
  for (let i = 0; i < text.length; i++) {
    const ch = text[i];
    const next = text[i + 1];
    if ((bash ? ch === '\\' : ch === '`') && quote !== "'") i++;
    else if (quote === "'") quote = ch === "'" ? '' : quote;
    else if (ch === quote) quote = '';
    else if (!quote && QUOTE_CHAR.test(ch)) quote = ch;
    else if ((ch === '$' && next === '(') || (bash && !quote && next === '(' && (ch === '<' || ch === '>'))) {
      const end = closingParen(text, i + 2, bash);
      found.push(text.slice(i + 2, end));
      i = end;
    } else if (bash && ch === '`') {
      const { body, end } = backtickSpan(text, i + 1);
      found.push(body);
      i = end;
    }
  }
  return found;
}

/**
 * Every segment of `text` and, to MAX_NESTING levels, of every command text a segment runs (a shell's `-c` string, `eval`,
 * `su -c`, `find -exec`, `ssh`, `trap`, a substitution): [{ text, after, shell }], the nested ones after their parent.
 */
export function nestedSegments(text, shell, depth = 0) {
  return [...segments(text, { shell })].flatMap((seg) => {
    const runs = depth >= MAX_NESTING ? [] : commandRuns(seg.text, shell);
    return [{ ...seg, shell }, ...runs.flatMap((run) => nestedSegments(run.text, run.shell, depth + 1))];
  });
}

/** The command texts one segment runs: its lead command's operand strings (runnerTexts) and every substitution, each with its shell. */
export const commandRuns = (text, shell) => [
  ...runnerCommands(cleaned(commandTokens(text)), shell),
  ...substitutions(text, shell).map((inner) => ({ text: inner, shell })),
];

// Bash runs nothing from `\$(...)`: it is a syntax error, so the `(` at `at` opens no command.
const deadGroup = (text, at, shellName) => shellName !== 'powershell' && text.startsWith(ESCAPED_DOLLAR, at - ESCAPED_DOLLAR.length);

/**
 * The text inside every unquoted parenthesis pair of a segment, at any depth: `(git x).Count` runs `git x`. A `)` whose
 * opener stands in an earlier segment closes the text before it (the first such `)`: the segment read whole covers the
 * rest); a `(` closed in a later segment opens the text after it.
 */
export function groupBodies(text, shellName) {
  const opened = [];
  const bodies = [];
  let stray = false;
  for (const token of lex(text, { shell: shellName, flat: true }).tokens) {
    if (token.kind === 'open' && token.op.endsWith('(')) opened.push(deadGroup(text, token.start, shellName) ? text.length : token.end);
    else if (token.kind === 'close' && token.op === ')') {
      const from = opened.pop();
      if (from !== undefined || !stray) bodies.push(text.slice(from ?? 0, token.start));
      stray ||= from === undefined;
    }
  }
  return [...bodies, ...opened.map((from) => text.slice(from))];
}

const callHits = (text, ctx, lead) => {
  const words = cleaned(shellArgs(withoutRedirects(text)));
  const at = leadIndex(words, lead.isLead);
  return { at, hits: at >= 0 ? lead.hitsOf(words.slice(at), { ...ctx, text, lead: words.slice(0, at) }) : [] };
};

// The positions of the `{` and `}` of one word that stand outside its quotes and behind no escape.
function bareBraces(word, escape) {
  const found = [];
  let quote = '';
  for (let i = 0; i < word.length; i++) {
    const ch = word[i];
    if (ch === escape && quote !== "'") i++;
    else if (quote) quote = ch === quote ? '' : quote;
    else if (QUOTE_CHAR.test(ch)) quote = ch;
    else if (ch === '{' || ch === '}') found.push(i);
  }
  return found;
}

// Every unquoted `(`, `)`, `{` and `}` of a segment as the lexer reads it, and where a `}` standing apart ends a block.
function blockMarks(text, shellName) {
  const marks = [];
  const ends = [];
  const escape = shellName === 'powershell' ? '`' : '\\';
  for (const token of lex(text, { shell: shellName, flat: true }).tokens) {
    if ((token.kind === 'open' && token.op.endsWith('(')) || (token.kind === 'close' && token.op === ')')) {
      marks.push({ mark: token.op.slice(-1), at: token.start, after: token.end });
    } else if (token.kind === 'word') {
      for (const at of bareBraces(token.raw, escape).map((i) => token.start + i)) {
        marks.push({ mark: text[at], at, after: at + 1 });
        if (text[at] === '}' && BLANK.test(text[at - 1] ?? '')) ends.push(at);
      }
    }
  }
  return { marks, ends };
}

// `${ROOT}/git` and `$(pwd)/git` go on with the same word past the closer: no command starts there.
const gluedOn = (text, { mark, after }) => (mark === ')' || mark === '}') && WORD_GOES_ON.test(text[after] ?? '');

const pastPrefix = (text, from) => {
  TAIL_PREFIX.lastIndex = from;
  return from + TAIL_PREFIX.exec(text)[0].length;
};

/**
 * The command after every `)`, `{` and `}` of a segment, past what closes or opens around it (`.Count`, `then`, `do`), up
 * to a closing brace that stands apart: what a compound statement runs after its condition, inside its block or behind it.
 */
function blockTails(text, { marks, ends }) {
  const tails = [];
  let covered = 0;
  let next = 0;
  for (const found of marks) {
    // A mark inside the prefix already skipped leads to the same tail.
    if (found.mark === '(' || found.after < covered || (found.mark === '}' && gluedOn(text, found))) continue;
    covered = pastPrefix(text, found.after);
    while (next < ends.length && ends[next] < covered) next++;
    tails.push(trimEnd(text.slice(covered, ends[next] ?? text.length), TAIL_END));
  }
  return tails;
}

// The text between each mark and the next: a command start that no closer or block end hides. The pieces never overlap.
function markPieces(text, { marks }, shell) {
  let next = 0;
  return marks.filter((found) => !gluedOn(text, found) && !(found.mark === '(' && deadGroup(text, found.at, shell))).map((found) => {
    const from = pastPrefix(text, found.after);
    while (next < marks.length && marks[next].at < from) next++;
    return trimEnd(text.slice(from, marks[next]?.at ?? text.length), TAIL_END);
  });
}

/**
 * The command texts of a segment's group bodies, block tails and pieces between marks, the parentheses around each cut,
 * none twice. `cut` is true when together they outrun the reading budget: each is then only its start, which no caller may
 * take for the whole command.
 */
function innerParts(text, shell) {
  const marks = blockMarks(text, shell);
  const found = [...new Set([...groupBodies(text, shell), ...blockTails(text, marks), ...markPieces(text, marks, shell)]
    .map((part) => trimEnd(trimStart(part, PART_OPEN), PART_CLOSE)).filter(Boolean))];
  const cut = found.reduce((total, part) => total + part.length, 0) > PARTS_BUDGET;
  const limit = Math.ceil(PARTS_BUDGET / Math.max(found.length, 1));
  return { parts: cut ? found.map((part) => part.slice(0, limit)) : found, cut };
}

/** `hits` without repeats: a command read both whole and in a part is one judgement. */
function distinct(hits) {
  const seen = new Set();
  return hits.filter((hit) => !seen.has(JSON.stringify(hit)) && seen.add(JSON.stringify(hit)));
}

/**
 * The hits of one segment's lead command, found past wrappers and grouping words, of every such command in a
 * parenthesised group or a block, and in a command any of these runs from its operands or a substitution, to MAX_NESTING
 * levels. A group or block only ever adds a judgement. A segment with too much in its groups to read also gets the hits
 * of `lead.tooMany(ctx)`.
 */
export function leadCommandHits(text, ctx, lead, depth = 0) {
  const whole = callHits(text, ctx, lead);
  const inner = innerParts(text, ctx.shell);
  const parts = inner.parts.map((part) => ({ part, ...callHits(part, ctx, lead) }));
  const own = [...whole.hits, ...parts.flatMap((p) => p.hits), ...(inner.cut && lead.tooMany ? lead.tooMany(ctx) : [])];
  if (depth >= MAX_NESTING) return distinct(own);
  const runs = [
    ...[{ part: text, at: whole.at }, ...parts].flatMap((p) => (p.at >= 0 ? [] : runnerCommands(cleaned(commandTokens(p.part)), ctx.shell))),
    ...substitutions(text, ctx.shell).map((inner) => ({ text: inner, shell: ctx.shell })),
  ];
  const run = runs.flatMap((r) => [...segments(r.text, { shell: r.shell })].flatMap((seg) => leadCommandHits(seg.text, { ...ctx, shell: r.shell }, lead, depth + 1)));
  return distinct([...own, ...run]);
}
