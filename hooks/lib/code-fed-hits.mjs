// code-fed-hits.mjs — the hits of a command that may feed text into an interpreter (KIT-T1967, KIT-T1970, KIT-T1971, KIT-T1973).
//   feedsCode(text, shell, raw) -> true when a pipe or an input redirect stands in the text and an interpreter is named or a feed is unplaced
//   codeFedHits(text, options, scan, blind) -> [hit]
// Closed by default: codeHit judges the whole text in the directory of each segment an interpreter word stands in, or of every
// segment when those are not read exactly. The line is scanned as any command, except the heredoc bodies of node and python that
// are provenInert (inert-code-body.mjs): those are cut, and each substitution an unquoted one runs is scanned as a command of its
// own, where its opener runs and with the variables the opener's segment holds. Every hit carries `from`, the directory its path is
// relative to. A line the splitter cannot read exactly is scanned whole. Code that can reach a shell and arrives by a pipe is data
// the scan cannot see into: a write word anywhere in the command is a hit (`options.ambiguous` builds it, else UNREAD_HIT).
// `scan` is scanAllShellWrites; `blind(text, dir, pieces)` is its write-word search that ignores quoting; `pieces` (the exact segments, when the line's quoting resolved) replace its blind split.

import { INTERPRETER_MENTION, namesInterpreter, splitHeredocs } from './heredoc-split.mjs';
import { heredocSubstitutions } from './printer-substitutions.mjs';
import { commandCwd } from './shell-cwd.mjs';
import { segments } from './shell-segments.mjs';
import { assignedValues } from './shell-variables.mjs';
import { leaderValues } from './variable-leader.mjs';
import { withOuter } from './outer-values.mjs';
import { provenInert } from './inert-code-body.mjs';
import { SHELL_CAPABLE } from './shell-capable-code.mjs';
import { blankSpans, inertSpans, pipesOnlyIntoReaders } from './inert-spans.mjs';
import { maskFileNames } from './file-name-words.mjs';

const FEEDS_STDIN = /[<|]/;
const SPAN_LENGTH = 80;
export const UNREAD_PATH = '(unread code)';
const listed = (found) => [].concat(found || []);

/** The blocking hit for text the scan cannot read: the gate's own ambiguity hit when it gave a builder, else a generic one. */
export const unreadHit = (ambiguous, ambiguity) => (ambiguous ? ambiguous(ambiguity) : { path: UNREAD_PATH, ambiguous: true, ambiguity });

/** A pipe or input redirect stands in the text and an interpreter is named, in the raw text or by the lexer, or a feed is not placed exactly; `raw` is the line before the data-heredoc cut. Text that feeds nothing (inertSpans) is left out of the first two tests. */
export function feedsCode(text, shell = '', raw = text) {
  const open = blankSpans(text, inertSpans(text, { shell }));
  if (!FEEDS_STDIN.test(open)) return false;
  if (new RegExp(INTERPRETER_MENTION.source, 'i').test(open)) return true;
  const split = splitHeredocs(raw, { shell });
  if (!split) return namesInterpreter(raw, { shell });
  return split.codeAts.length > 0 || split.pipedCode || !split.exact;
}

export function codeFedHits(text, options, scan, blind) {
  const { shell = '', codeHit, outer = null, ambiguous } = options;
  const base = options.cwd ?? process.cwd();
  const split = splitHeredocs(text, { shell }) ?? { bare: text, expanded: [], codeAts: [], exact: false, pipedCode: true };
  const parts = segments(text, { shell });
  const whereFrom = (command, start, found) => found.from || commandCwd(command, start, { upto: found.segment, shell });
  const dirAt = (at) => commandCwd(text, base, { upto: at, shell });
  const placed = split.exact && split.codeAts.length ? split.codeAts : [...parts.keys()];
  const codeDirs = [...new Set(placed.map(dirAt))];
  const code = listed(codeHit(text)).flatMap((found) => codeDirs.map((dir) => ({ ...found, from: found.from || dir })));
  const around = scan(split.bare, { ...options, codeFed: true }).map((found) => ({ ...found, from: whereFrom(split.bare, base, found) }));
  const variables = withOuter(assignedValues(parts, shell), outer?.vars, text, shell);
  const leaders = withOuter(leaderValues(parts, shell), outer?.leaders, text, shell);
  const inBodies = split.expanded.flatMap(({ text: body, at }) => {
    const opened = dirAt(at);
    const nested = { ...options, cwd: opened, codeFed: false, outer: { vars: variables.get(parts[at]), leaders: leaders.get(parts[at]) } };
    return heredocSubstitutions(body).flatMap((run) => scan(run, nested).map((found) => ({ ...found, from: whereFrom(run, opened, found) })));
  });
  const readersOnly = pipesOnlyIntoReaders(text, { shell });
  const searched = readersOnly ? maskFileNames(text) : text;
  const pieces = parts.ambiguous ? null : (readersOnly ? segments(searched, { shell }) : parts);
  const trigger = split.pipedCode && (!provenInert(text) || SHELL_CAPABLE.test(text)) ? blind(searched, base, pieces) : '';
  const ambiguity = { reason: 'code piped into an interpreter that may reach a shell', at: 0, span: text.slice(0, SPAN_LENGTH), trigger };
  const piped = trigger ? [unreadHit(ambiguous, ambiguity)] : [];
  return [...code, ...around, ...inBodies, ...piped];
}
