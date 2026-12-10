#!/usr/bin/env node
// md-apply.test.mjs — a reformat is written only when no word changed (KIT-D188): the fidelity check accepts markdown and
// whitespace changes and refuses an added, dropped or changed word with the diff; the write replaces the body and leaves the
// frontmatter byte for byte. Run: node scripts/md-apply.test.mjs

import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { applyReformat, extractBody } from './md-apply.mjs';
import { checkFidelity, words } from './md-fidelity.mjs';

let passed = 0;
const ok = (name, fn) => { fn(); passed += 1; console.log(`  ok    ${name}`); };

const SLAB = '**Decision:** A settlement is never isolated. Ramps are needed (1) an off-ramp from the highway (2) an on-ramp back to it. **Maintainer:** "No isolated towns." **Why:** the road system connects places. Faults, each to fix: the west gate, the east gate.';
const FORMATTED = `**Decision:** A settlement is never isolated. Ramps are needed

1. an off-ramp from the highway
2. an on-ramp back to it.

**Maintainer:** "No isolated towns."

**Why:** the road system connects places.

Faults, each to fix:

- the west gate
- the east gate.
`;

ok('words: markdown markers, list markers, enumerators and whitespace are not words', () => {
  assert.deepEqual(words('**Why:** a `b`\n\n- c _d_\n1. e (2) f'), ['Why:', 'a', 'b', 'c', 'd', 'e', 'f']);
});

ok('a slab split into labelled paragraphs and lists passes', () => assert.equal(checkFidelity(SLAB, FORMATTED).ok, true));

ok('a dropped word is refused and the diff names it', () => {
  const r = checkFidelity(SLAB, FORMATTED.replace('the road system', 'the system'));
  assert.equal(r.ok, false);
  assert.match(r.diff, /before: .*road/);
});

ok('an added word and a changed word are refused', () => {
  assert.equal(checkFidelity(SLAB, FORMATTED.replace('never isolated', 'never ever isolated')).ok, false);
  assert.equal(checkFidelity('The limit is 5. Done.', 'The limit is 6.\n\nDone.').ok, false);
  assert.equal(checkFidelity('The limit is 5. Done.', 'The limit is 5.\n\nDone.').ok, true);
});

ok('changed `## ` headings and a toggled checkbox are refused', () => {
  const ticket = '## Description\nwhy\n\n## Acceptance Criteria\n- [ ] one\n- [x] two\n';
  assert.equal(checkFidelity(ticket, ticket.replace('## Description\nwhy', '## Description\n\nwhy')).ok, true);
  assert.equal(checkFidelity(ticket, ticket.replace('## Description', '## Summary')).ok, false);
  assert.equal(checkFidelity(ticket, ticket.replace('[ ] one', '[x] one')).ok, false);
});

const root = mkdtempSync(join(tmpdir(), 'kit-md-apply-'));
const aiDir = join(root, '.ai');
mkdirSync(join(aiDir, 'decisions'), { recursive: true });
mkdirSync(join(aiDir, 'tickets'), { recursive: true });
const FRONT = '---\nid: ZZ-D001\ntitle: slab\nsummary: s\ndate: 2026-12-10\nsource: chat\n---\n';
const decisionPath = join(aiDir, 'decisions', 'ZZ-D001-slab.md');
writeFileSync(join(aiDir, 'config.yml'), 'ids:\n  key: "ZZ"\n  pad: 3\n');
writeFileSync(decisionPath, `${FRONT}\n\n${SLAB}\n`);
const ticketPath = join(aiDir, 'tickets', 'ZZ-T001-x.md');
const TICKET = '---\nid: ZZ-T001\ntitle: x\nstatus: todo\n---\n\n## Description\nwhy it matters\n\n## Notes\nnote one note two\n\n## History\n- [2026-12-10 10:00] (created) x\n';
writeFileSync(ticketPath, TICKET);
const decision = { aiDir, id: 'ZZ-D001', path: decisionPath };
const ticket = { aiDir, id: 'ZZ-T001', path: ticketPath };

try {
  ok('a refused reformat leaves the item byte for byte', () => {
    const before = readFileSync(decisionPath, 'utf8');
    const r = applyReformat({ item: decision, text: FORMATTED.replace('Faults', 'Defects') });
    assert.equal(r.ok, false);
    assert.equal(r.applied, false);
    assert.equal(readFileSync(decisionPath, 'utf8'), before);
  });

  ok('a dry run checks and writes nothing', () => {
    const before = readFileSync(decisionPath, 'utf8');
    const r = applyReformat({ item: decision, text: FORMATTED, dryRun: true });
    assert.deepEqual([r.ok, r.applied], [true, false]);
    assert.equal(readFileSync(decisionPath, 'utf8'), before);
  });

  ok('a decision body is replaced, the frontmatter is untouched and a History line records it', () => {
    const r = applyReformat({ item: decision, text: FORMATTED });
    assert.deepEqual([r.ok, r.applied], [true, true]);
    const after = readFileSync(decisionPath, 'utf8');
    assert.ok(after.startsWith(FRONT), 'frontmatter byte for byte');
    assert.ok(after.includes('\n**Maintainer:** "No isolated towns."\n\n**Why:**'));
    assert.match(after, /\n## History\n- \[\d{4}-\d\d-\d\d \d\d:\d\d\] \(edit\) Body replaced\n$/);
  });

  ok('a ticket body keeps its sections and History, and the new body is what extract hands out', () => {
    const text = TICKET.slice(TICKET.indexOf('## Description'), TICKET.indexOf('## History')).replace('note one note two', 'note one\n\nnote two');
    assert.equal(applyReformat({ item: ticket, text }).applied, true);
    const after = readFileSync(ticketPath, 'utf8');
    assert.ok(after.startsWith(TICKET.slice(0, TICKET.indexOf('## Description'))));
    assert.match(after, /## Notes\nnote one\n\nnote two\n\n## History\n- \[2026-12-10 10:00\] \(created\) x\n- \[.*\] \(edit\) Body replaced\n$/);
    assert.equal(extractBody(ticket), text.trim() + '\n');
  });

  ok('an empty reformat is refused', () => assert.equal(applyReformat({ item: ticket, text: '  \n' }).ok, false));
  console.log(`${passed} passed`);
} finally {
  rmSync(root, { recursive: true, force: true });
}
