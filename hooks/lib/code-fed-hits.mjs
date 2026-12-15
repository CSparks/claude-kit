// code-fed-hits.mjs — the hits of a command that feeds a heredoc or a pipe into an interpreter (KIT-T1967, KIT-T1970).
//   codeFedHits(text, options, scan) -> [hit]
// codeHit judges the code; the line without the interpreter's heredoc bodies is scanned as any command, and each substitution an
// unquoted body runs is scanned as a command of its own. Every hit carries `from`, the directory its path is relative to, since
// its segment index counts the cut line. A line the splitter cannot read exactly is scanned whole. `scan` is scanAllShellWrites.

import { splitHeredocs } from './heredoc-split.mjs';
import { substitutionBodies } from './printer-substitutions.mjs';
import { commandCwd } from './shell-cwd.mjs';

const QUOTE_CHARS = /["']/g;
const listed = (found) => [].concat(found || []);

export function codeFedHits(text, options, scan) {
  const { shell = '', codeHit } = options;
  const base = options.cwd ?? process.cwd();
  const split = splitHeredocs(text, { shell }) ?? { bare: text, expanded: [], codeAts: [] };
  const whereFrom = (command, start, found) => found.from || commandCwd(command, start, { upto: found.segment, shell });
  // The code judged is the whole text's: a hit may come from any body, so it is judged in the directory of each one.
  const codeDirs = [...new Set((split.codeAts.length ? split.codeAts : [undefined]).map((at) => commandCwd(text, base, { upto: at, shell })))];
  const code = listed(codeHit(text)).flatMap((found) => codeDirs.map((dir) => ({ ...found, from: found.from || dir })));
  const around = scan(split.bare, { ...options, codeFed: true }).map((found) => ({ ...found, from: whereFrom(split.bare, base, found) }));
  const inBodies = split.expanded.flatMap(({ text: body, at }) => {
    const opened = commandCwd(text, base, { upto: at, shell });
    return substitutionBodies(body.replace(QUOTE_CHARS, ' ')).flatMap((run) => scan(run, { ...options, cwd: opened, codeFed: false })
      .map((found) => ({ ...found, from: whereFrom(run, opened, found) })));
  });
  return [...code, ...around, ...inBodies];
}
