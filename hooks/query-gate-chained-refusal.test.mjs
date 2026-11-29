#!/usr/bin/env node
// query-gate-chained-refusal.test.mjs — KIT-T1646: a one-file read or search refused inside a chained Bash call says that
// nothing in the call ran, its other segments included, and names the call, so a `git stash list` chained after a `head`
// is rerun instead of read as empty. A single-segment refusal keeps the plain line.
// Run: node hooks/query-gate-chained-refusal.test.mjs

import { adopted, cleanup, hook, reporter } from './test-harness.mjs';

const { ok, done } = reporter('query-gate-chained-refusal');
const NOTHING_RAN = 'NOTHING in this call ran, its other segments included';
const gate = (command, repo) => hook('query-gate.mjs', { tool_name: 'Bash', tool_input: { command } }, repo);

try {
  const repo = adopted(false);
  const read = gate('head -n 40 src/notes.cpp && git stash list', repo);
  ok('a head of a named file chained before git stash list is refused', read.code === 2);
  ok('the read block says nothing in the call ran and names the whole call', read.out.includes(NOTHING_RAN) && read.out.includes('git stash list'));

  const search = gate('git stash list; grep -n usePhysics src/notes.cpp', repo);
  ok('a grep of a named file chained after git stash list says the same', search.code === 2 && search.out.includes(NOTHING_RAN) && search.out.includes('git stash list'));

  const single = gate('head -n 40 src/notes.cpp', repo);
  ok('control: a single-segment refusal keeps the plain chained-command line', single.code === 2 && !single.out.includes(NOTHING_RAN)
    && single.out.includes('keep the other segments in Bash as written'));
} finally {
  cleanup();
}
done();
