#!/usr/bin/env node
// query-gate-chained-refusal.test.mjs — KIT-T1646: a one-file read or search refused inside a chained Bash call says that
// nothing in the call ran and names each other pipeline that did work of its own, so a `git stash list` chained after a
// `head` is rerun instead of read as empty. A `cd`, the feed or consumer of the refused segment (one pipeline) and a
// single-segment refusal keep the plain line.
// Run: node hooks/query-gate-chained-refusal.test.mjs

import { adopted, cleanup, hook, reporter } from '../test-harness.mjs';

const { ok, done } = reporter('query-gate-chained-refusal');
const NOTHING_RAN = 'NOTHING in this call ran';
const PLAIN = 'keep the other segments in Bash as written';
const gate = (command, repo) => hook('query-gate.mjs', { tool_name: 'Bash', tool_input: { command } }, repo);
const plain = (r) => r.code === 2 && !r.out.includes(NOTHING_RAN) && r.out.includes(PLAIN);

try {
  const repo = adopted(false);
  const read = gate('head -n 40 src/notes.cpp && git stash list', repo);
  ok('a head of a named file chained before git stash list is refused', read.code === 2);
  ok('the read block says nothing in the call ran and names git stash list as not run', read.out.includes(NOTHING_RAN) && read.out.includes('`git stash list` did not run either'));

  const search = gate('git stash list; git status --short; grep -n usePhysics src/notes.cpp', repo);
  ok('a grep chained after two commands names both as not run', search.code === 2 && search.out.includes('`git stash list`, `git status --short` did not run either'));

  ok('control: a single-segment refusal keeps the plain line', plain(gate('head -n 40 src/notes.cpp', repo)));
  ok('control: a cd before the refused read keeps the plain line', plain(gate('cd src && head -n 5 notes.cpp', repo)));
  ok('control: the feed of a refused search is the same pipeline, plain line', plain(gate('cat src/notes.cpp | grep foo', repo)));
  ok('control: the consumer of a refused read is the same pipeline, plain line', plain(gate('head -n 5 src/notes.cpp | wc -l', repo)));
} finally {
  cleanup();
}
done();
