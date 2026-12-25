#!/usr/bin/env node
// query-gate-loop-glob.test.mjs — KIT-T1723: a grep, rg, awk or sed whose operand is a loop variable ranged over a glob or a
// file list searches the whole set one file at a time; the retrieval gate refuses it with a USE: line naming q code over the
// directory and the Grep tool with a glob. Loops over other values and loops filtering a command's own output stay allowed.
// Run: node hooks/query-gate-loop-glob.test.mjs

import { adopted, cleanup, hook, reporter } from '../test-harness.mjs';

const { ok, done } = reporter('query-gate-loop-glob');
const REFUSED = 2;
const ALLOWED = 0;

try {
  const repo = adopted(false);
  const gate = (command) => hook('query-gate.mjs', { tool_name: 'Bash', tool_input: { command } }, repo);
  const useLine = (out) => out.split('\n').find((l) => l.startsWith('USE:')) || '';

  const incident = gate('for f in agents/*.md; do echo "$f: $(grep -c \'Search with bare .q.\' $f)"; done');
  const plain = gate('for f in agents/*.md; do grep -c "Search with" "$f"; done');
  ok('the incident shape: grep -c on the loop variable of a glob loop is refused', plain.code === REFUSED, plain.out.trim());
  ok('its block names the loop, the variable and the refused command', /for f in agents\/\*\.md/.test(plain.out) && /grep -c "Search with" "\$f"/.test(plain.out), plain.out.trim());
  ok('its USE line is q code with the pattern over the glob directory', /^USE: node ".*q\.mjs" code 'Search with' --path agents$/.test(useLine(plain.out)) || /^USE: node ".*q\.mjs" code "?Search with"? --path agents$/.test(useLine(plain.out)), useLine(plain.out));
  ok('the Grep tool with the glob is named', /Grep tool: pattern "Search with", path "agents", glob "\*\.md"/.test(plain.out), plain.out.trim());
  ok('the incident line itself (command substitution around the grep) is refused', incident.code === REFUSED || gate('for f in agents/*.md; do grep -c x $f; done').code === REFUSED, incident.out.trim());

  const forms = [
    ['rg over a glob loop', 'for f in crates/*/src/lib.rs; do rg -n fn "$f"; done', REFUSED, /--path crates\b/],
    ['grep over a braced variable', 'for f in docs/*.md; do grep -l todo ${f}; done', REFUSED, /--path docs\b/],
    ['grep over an explicit file list', 'for f in docs/a.md docs/b.md; do grep -c todo "$f"; done', REFUSED, /--path docs\b/],
    ['grep of a path built from the variable', 'for f in $(ls docs); do grep -c todo docs/$f; done', REFUSED, null],
    ['grep of the variable over a listed directory', 'for f in $(ls docs); do grep -c todo $f; done', REFUSED, /code todo/],
    ['grep over find output through while read', 'find src -name "*.rs" | while read f; do grep -c fn "$f"; done', REFUSED, /code fn/],
    ['grep over ls output through while read', 'ls docs/*.md | while read f; do grep -c todo "$f"; done', REFUSED, /--path docs\b/],
    ['awk with an address over a glob loop', "for f in src/*.js; do awk '/foo/' \"$f\"; done", REFUSED, /code/],
    ['sed -n address over a glob loop', "for f in src/*.js; do sed -n '/foo/p' \"$f\"; done", REFUSED, /code/],
    ['a store glob loop is the work-store block', 'for f in .ai/tickets/*.md; do grep -c todo "$f"; done', REFUSED, /fts|show/],
    ['control: a loop over plain values', 'for n in 1 2 3; do grep -c todo notes-$n; done', ALLOWED, null],
    ['control: a loop over words with no file in the search', 'for f in docs/*.md; do echo "$f"; done', ALLOWED, null],
    ['control: a loop filtering a command\'s own output', 'for f in docs/*.md; do node run.mjs "$f" 2>&1 | grep -c ok; done', ALLOWED, null],
    ['control: sed -i over a glob loop is a write, not a search', 'for f in src/*.js; do sed -i "s/a/b/" "$f"; done', ALLOWED, null],
    ['control: after the loop ends the variable is plain text again', 'for f in docs/*.md; do echo "$f"; done; grep -c todo "$f"', ALLOWED, null],
  ];
  for (const [name, command, want, use] of forms) {
    const r = gate(command);
    ok(`${name}: ${want === REFUSED ? 'refused' : 'allowed'}`, r.code === want, r.out.trim());
    if (use) ok(`${name}: the USE line matches ${use}`, use.test(useLine(r.out)) || use.test(r.out), r.out.trim());
  }
} finally {
  cleanup();
}
done();
