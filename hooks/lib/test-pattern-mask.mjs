// test-pattern-mask — blanks the quoted regular expression `node` takes as `--test-name-pattern` or `--test-skip-pattern`
// (KIT-T2234): node matches test names with it and runs none of its words.
//
//   maskTestPattern(segmentText, shell) -> the same text, each such value's characters replaced, same length
//
// Only node's own options count: those of a segment `node` leads (past assignments and `timeout <n>`), up to the first word
// that is no option. A value the shell runs something for (`$(`, a backtick) stays as written.

import { words } from './shell-lexer.mjs';

const ASSIGNMENT = /^[A-Za-z_]\w*=/;
const NODE = /^node(?:\.exe)?$/;
const TIMEOUT = 'timeout';
const DURATION = /^\d+(?:\.\d+)?[smhd]?$/;
const FLAG = /^--test-(?:name|skip)-pattern(=?)/;
const QUOTED = /^(?:"[^"]*"|'[^']*')$/;
const RUNS = /^"[\s\S]*(?:\$\(|`)/;
const FILLER = 'x';

/** The span inside the quotes of `value`, which starts at `at`, or null when it is not one inert quoted string. */
const inside = (value, at) => (QUOTED.test(value) && !RUNS.test(value) ? [at + 1, at + value.length - 1] : null);

function patternSpans(tokens) {
  let i = tokens.findIndex((token) => !ASSIGNMENT.test(token.raw));
  if (tokens[i]?.raw === TIMEOUT && DURATION.test(tokens[i + 1]?.raw ?? '')) i += 2;
  if (!NODE.test(tokens[i]?.raw ?? '')) return [];
  const spans = [];
  for (i += 1; tokens[i]?.raw.startsWith('-'); i++) {
    const flag = FLAG.exec(tokens[i].raw);
    if (!flag) continue;
    const separate = !flag[1];
    const token = separate ? tokens[++i] : tokens[i];
    const span = token && inside(token.raw.slice(separate ? 0 : flag[0].length), token.start + (separate ? 0 : flag[0].length));
    if (span) spans.push(span);
  }
  return spans;
}

export const maskTestPattern = (text, shell) => patternSpans(words(text, { shell }))
  .reduce((out, [from, to]) => `${out.slice(0, from)}${FILLER.repeat(to - from)}${out.slice(to)}`, text);
