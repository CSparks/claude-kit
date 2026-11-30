#!/usr/bin/env node
// shell-tokens-backslash-newline.test.mjs — KIT-T1668: a backslash-newline inside double quotes is an escape for bash, so the
// tokenizer keeps the quoted span whole and dequoted drops the pair; a gated command placed after it in a `bash -c` string is
// still judged (the parse never differs from bash's, so `bash -c "echo \<newline>; git clean -f -- theirs.rs"` is refused).
// Run: node hooks/shell-tokens-backslash-newline.test.mjs

import { dequoted, shellTokens, unquoteSpans, WHOLLY_QUOTED } from './lib/shell-segments.mjs';
import { discardHarness } from './source-shell-gate-discard-harness.mjs';

const { check, passes_, stops, seed, finish } = discardHarness();
const SPLIT = 'echo \\\n; git clean -f -- theirs.rs';

try {
  seed();
  const tokens = shellTokens(`bash -c "${SPLIT}"`);
  check('the double-quoted span across a backslash-newline is one token', tokens.length === 3 && tokens[2] === `"${SPLIT}"`);
  check('it reads as wholly quoted', WHOLLY_QUOTED.test(tokens[2]));
  check('dequoted drops the backslash-newline as bash does', dequoted(tokens[2]) === 'echo ; git clean -f -- theirs.rs');
  check('a CRLF backslash-newline is dropped too', dequoted('"a \\\r\nb"') === 'a b');
  check('unquoteSpans keeps the span whole across it', !unquoteSpans(`"${SPLIT}"`).includes('"'));
  check("bash -c with a backslash-newline before git clean of another writer's file is refused", stops(`bash -c "${SPLIT}"`));
  check("control: the same git clean of the caller's own file passes", passes_('bash -c "echo \\\n; git clean -f -- mine.rs"'));
} finally {
  finish();
}
