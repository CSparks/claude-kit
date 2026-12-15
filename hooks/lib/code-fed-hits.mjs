// code-fed-hits.mjs — the hits of a command that feeds a heredoc or a pipe into an interpreter (KIT-T1967, KIT-T1970, KIT-T1971).
//   feedsCode(text) -> true when the text may feed a heredoc or a pipe into node or python
//   codeFedHits(text, options, scan, blind) -> [hit]
// codeHit judges the code in the directory of each segment an interpreter reads from; when those segments are not read exactly it
// is judged in the directory of every segment. The line without the interpreters' heredoc bodies is scanned as any command, and
// each substitution an unquoted body runs is scanned as a command of its own, where its opener runs and with the variables the
// opener's segment holds. Every hit carries `from`, the directory its path is relative to, since its segment index counts the cut
// line. A line the splitter cannot read exactly is scanned whole. Code that can reach a shell and arrives by a pipe is data the
// scan cannot see into: a write word anywhere in the command is a hit through `options.ambiguous`, as for ambiguous quoting.
// `scan` is scanAllShellWrites; `blind(text, dir)` is its write-word search that ignores quoting.

import { splitHeredocs } from './heredoc-split.mjs';
import { heredocSubstitutions } from './printer-substitutions.mjs';
import { commandCwd } from './shell-cwd.mjs';
import { segments } from './shell-segments.mjs';
import { assignedValues } from './shell-variables.mjs';
import { leaderValues } from './variable-leader.mjs';
import { withOuter } from './outer-values.mjs';
import { SHELL_CAPABLE } from './shell-capable-code.mjs';

const HEREDOC_CODE = /\b(?:node|python3?)(?:\.exe)?\s+-?\s*<<-?/i;
const PIPED_CODE = /\|[^|;&\n]*?(?<![\w.-])(?:node|python3?|py)(?:\.exe)?(?:\s+-)?\s*(?:$|[|;&\n])/i;
const SPAN_LENGTH = 80;
const listed = (found) => [].concat(found || []);

export const feedsCode = (text) => HEREDOC_CODE.test(text) || PIPED_CODE.test(text);

export function codeFedHits(text, options, scan, blind) {
  const { shell = '', codeHit, outer = null, ambiguous } = options;
  const base = options.cwd ?? process.cwd();
  const split = splitHeredocs(text, { shell }) ?? { bare: text, expanded: [], codeAts: [], exact: false };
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
  const trigger = ambiguous && PIPED_CODE.test(text) && SHELL_CAPABLE.test(text) ? blind(text, base) : '';
  const piped = trigger ? [ambiguous({ reason: 'shell-capable code piped into an interpreter', at: 0, span: text.slice(0, SPAN_LENGTH), trigger })] : [];
  return [...code, ...around, ...inBodies, ...piped];
}
