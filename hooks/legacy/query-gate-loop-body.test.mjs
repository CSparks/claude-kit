#!/usr/bin/env node
// query-gate-loop-body.test.mjs — KIT-T1647: a one-file read or search inside a loop or conditional body (`do tail -n 1 f`,
// `then head f`, a loop variable in the path) is judged from its command word, so the keyword before it no longer lets it
// through. A loop over a command's own output filtered inline stays allowed.
// Run: node hooks/query-gate-loop-body.test.mjs

import { adopted, cleanup, hook, reporter } from '../test-harness.mjs';

const { ok, done } = reporter('query-gate-loop-body');
const gate = (command, repo) => hook('query-gate.mjs', { tool_name: 'Bash', tool_input: { command } }, repo).code;
const REFUSED = 2;
const ALLOWED = 0;

try {
  const repo = adopted(false);
  ok('a tail of a named file in a for-loop body is refused', gate('for f in a b; do tail -n 1 src/t.cpp; done', repo) === REFUSED);
  ok('a tail whose path holds the loop variable is refused', gate('for f in a b; do tail -n 1 target/t-$f.txt; done', repo) === REFUSED);
  ok('a head of a named file in a then branch is refused', gate('if true; then head -n 3 src/t.cpp; fi', repo) === REFUSED);
  ok('a grep of a named file in a while-loop body is refused', gate('while read x; do grep -n foo src/t.cpp; done', repo) === REFUSED);
  ok('control: a loop filtering a command\'s own output passes', gate('for f in a b; do node run.mjs $f 2>&1 | tail -n 1; done', repo) === ALLOWED);
  ok('control: a loop with no file read passes', gate('for f in a b; do echo $f; done', repo) === ALLOWED);
} finally {
  cleanup();
}
done();
