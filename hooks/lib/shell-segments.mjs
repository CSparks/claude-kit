// Split of a shell line into segments at the operators shell-lexer.mjs finds, each tagged with the operator BEFORE it
// ('start', '|', '||', '&&', ';', '&'). A newline is a ';'. Operators inside strings or escaped don't split; `>|`, `>&`,
// `<&`, `&>` and `&>>` are redirections, not separators; an operator inside a substitution or group splits too. Shared by
// the query gate and the search telemetry so both judge the same commands.
//
// A line whose quoting the lexer cannot resolve is ambiguous: the returned array carries `ambiguous: true` and
// `ambiguity: { reason, at, span }` (what, where, the text around it) and its segments cannot be trusted. A deny gate
// that sees the flag skips per-segment parsing and tests the raw command for its own target words anywhere (KIT-T705,
// KIT-D117), or judges the pieces from `blindSegments`, which split on every operator whatever the quoting.
//
// A caller passes the tool's `{ shell }` ('bash', 'powershell'; shellOfTool). Under bash a backslash escapes the next
// character outside single quotes (KIT-T941); under PowerShell a backtick does, and a backslash or backtick before a quote
// stays ambiguous. A `$'` or `$"` string, a backtick before a quote, an unclosed quote and, under PowerShell or an
// unknown shell, a typographic quote stay ambiguous. Without `shell` no escape is honoured and an escape before a quote
// anywhere is ambiguous.
//
// The bodies of quoted heredocs read by a data consumer are cut first (inert-heredoc.mjs, KIT-T784); the
// returned array carries the cut text as `.text` for gates that also test the raw command.

import { inertText } from './inert-heredoc.mjs';
import { msysToNative } from './msys-path.mjs';
import { lex } from './shell-lexer.mjs';

export { inertText };
export { readsTypographicQuote, TYPOGRAPHIC_QUOTE } from './shell-lexer.mjs';

export const AMBIGUOUS_MESSAGE = 'Ambiguous shell quoting: rewrite the command without escaped quotes, or put the code in a scratchpad file.';

// The one line a block prints for an ambiguity = { reason, at, span, trigger }: the construct, where it starts,
// its text, and the write word or operator the scan saw ('' when there is none).
export const describeAmbiguity = (a) => (a ? `Ambiguous span: ${a.reason} at character ${a.at}, near "${a.span}"; the write word that made it a hit: "${a.trigger}".` : '');

// The text between the operator tokens, each piece tagged with the operator before it.
function pieces(text, tokens) {
  const out = [];
  let from = 0;
  let after = 'start';
  for (const token of tokens) {
    if (token.kind !== 'op') continue;
    out.push({ text: text.slice(from, token.start), after });
    from = token.end;
    after = token.op;
  }
  out.push({ text: text.slice(from), after });
  return out;
}

// The text with each comment the lexer read blanked to spaces (offsets kept): a comment runs nothing, and its words are no command.
// Only text whose quoting is fully resolved, and a comment with no quote character in it (a quote there is where shells disagree
// on where the comment ends), is blanked.
const QUOTE_CHAR = /["']/;
function withoutComments(text, tokens) {
  let out = text;
  for (const token of tokens) {
    if (token.kind !== 'comment' || QUOTE_CHAR.test(text.slice(token.start, token.end))) continue;
    out = `${out.slice(0, token.start)}${' '.repeat(token.end - token.start)}${out.slice(token.end)}`;
  }
  return out;
}

export function segments(cmd, { shell = '' } = {}) {
  const text = inertText(cmd);
  const { tokens, ambiguity } = lex(text, { shell });
  const out = pieces(ambiguity ? text : withoutComments(text, tokens), tokens);
  out.ambiguous = ambiguity !== null;
  out.ambiguity = ambiguity;
  out.text = text;
  return out;
}

/** The escape-rule name `segments` takes for a hook payload's tool: PowerShell has its own, every other shell tool is bash. */
export const shellOfTool = (toolName) => (/powershell/i.test(String(toolName || '')) ? 'powershell' : 'bash');

/** Operator split that ignores quoting: the pieces a command leads with when quote pairing cannot be trusted. */
export const blindSegments = (cmd) => pieces(String(cmd), lex(cmd, { blind: true }).tokens);

// A double-quoted span holds backslash escapes as bash reads them (`"\"C:/Program Files\" --build"` is one word, KIT-T1666); the
// escaped character may be a newline, so a backslash-newline never ends the span early (KIT-T1668). Pairing a backslash with ANY
// next character finds the same closing quote bash does: only `\"` and `\\` change where a span ends, and bash escapes both.
const ARG = /(?:"(?:[^"\\]|\\[\s\S])*"|'[^']*'|[^\s"'])+/g;
export const WHOLLY_QUOTED = /^(?:"(?:[^"\\]|\\[\s\S])*"|'[^']*')$/;
const QUOTES = /["']/g;
// Inside double quotes bash drops a backslash-LF and keeps the character after `\"`, `\\`, `\$` and `` \` ``. A backslash
// before a CR is kept with the CR: bash joins no CR-LF line (KIT-T1669).
const DOUBLE_QUOTE_ESCAPE = /\\(["\\$`])|\\\n/g;

/** Whitespace-split tokens with every quoted span kept whole and its quotes in place. */
export const shellTokens = (text) => [...String(text).matchAll(ARG)].map((m) => m[0]);

/** One token without its quotes: only the outer pair when the token is one quoted span, so an inner quote survives; inside
 * double quotes `\"`, `\\`, `\$` and a backslash before a backtick read as the character they escape, and a backslash-newline
 * is dropped. */
export const dequoted = (token) => {
  if (!WHOLLY_QUOTED.test(token)) return token.replace(QUOTES, '');
  const inner = token.slice(1, -1);
  return token.startsWith('"') ? inner.replace(DOUBLE_QUOTE_ESCAPE, (_, kept) => kept ?? '') : inner;
};

const QUOTED_SPAN = /"((?:[^"\\]|\\[\s\S])*)"|'([^']*)'/g;

/** A token with each quoted span replaced by its content: `'it'"'"'s'` and `'it''s'` read back as the words they spell. */
export const unquoteSpans = (token) => String(token).replace(QUOTED_SPAN, (_, double, single) => double ?? single);

/** Whitespace-split arguments with a quoted span kept whole and its quotes dropped. */
export const shellArgs = (text) => shellTokens(text).map((t) => t.replace(QUOTES, '')).filter(Boolean);

// A shell path argument as a native path: quotes stripped, MSYS `/d/x` and `/tmp/x` turned into their Windows paths.
export const toPath = (p) => msysToNative(String(p).replace(/^["']|["']$/g, ''));

// The directory a `cd [/d] <dir>` segment moves to, or '' when the segment is not a cd.
export const cdTarget = (seg) => { const m = seg.match(/^cd\s+(?:\/d\s+)?(\S.*)$/s); return m ? toPath(m[1].trim()) : ''; };
