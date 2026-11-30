#!/usr/bin/env node
// shell-tokens-backslash-newline.test.mjs — KIT-T1668: a backslash-newline inside double quotes is an escape for bash, so the
// tokenizer keeps the quoted span whole and dequoted drops the pair; a gated command placed after it in a `bash -c` string is
// still judged (the parse never differs from bash's, so `bash -c "echo \<newline>; git clean -f -- theirs.rs"` is refused).
// KIT-T1669: a backslash-CR-LF is no continuation for bash, so dequoted keeps it and a command after it is judged on its own line.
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
  // KIT-T1669: bash joins only a backslash-LF; before a CR the backslash and the CR stay, and the LF is a newline.
  check('a backslash-CR-LF is kept as bash keeps it, never joined', dequoted('"a \\\r\nb"') === 'a \\\r\nb');
  const CRLF = 'echo \\\r\n; git clean -f -- theirs.rs';
  check('the double-quoted span across a backslash-CR-LF is one token', shellTokens(`bash -c "${CRLF}"`)[2] === `"${CRLF}"`);
  check("bash -c with a backslash-CR-LF before git clean of another writer's file is refused", stops(`bash -c "${CRLF}"`));
  check("bash -c with a backslash-CR-LF hiding git clean on its own line is refused", stops(`bash -c "echo hi \\\r\ngit clean -f -- theirs.rs"`));
  check('unquoteSpans keeps the span whole across it', !unquoteSpans(`"${SPLIT}"`).includes('"'));
  check("bash -c with a backslash-newline before git clean of another writer's file is refused", stops(`bash -c "${SPLIT}"`));
  check("control: the same git clean of the caller's own file passes", passes_('bash -c "echo \\\n; git clean -f -- mine.rs"'));
} finally {
  finish();
}
