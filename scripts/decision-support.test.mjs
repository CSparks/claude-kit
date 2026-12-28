#!/usr/bin/env node
// decision-support: a decision states as the maintainer's only what his quoted words hold (KIT-T2497). The first two drafts are
// those that put "one loop" and "one program each" on the record as his rulings.
// Run: node scripts/decision-support.test.mjs

import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { marked, maintainerQuotes, titleProblem, unsupported } from './decision-support.mjs';
import { recordDecision } from './t-decide.mjs';
import { reviseDecision } from './t-revise.mjs';

let passed = 0;
const ok = (name, fn) => { fn(); passed++; console.log(`  ok    ${name}`); };
const dirs = [];

function store() {
  const root = mkdtempSync(join(tmpdir(), 'kit-support-'));
  dirs.push(root);
  const dir = join(root, '.ai', 'decisions');
  mkdirSync(dir, { recursive: true });
  const key = `Z${Math.random().toString(36).slice(2, 7).toUpperCase()}`;
  writeFileSync(join(root, '.ai', 'config.yml'), `ids:\n  key: "${key}"\n  pad: 3\n`);
  return { root, dir };
}
const draft = ({ title, summary = '', body }) => `---\ntitle: ${title}\nsummary: ${summary}\nsource: chat\n---\n\n${body}\n`;
const written = (r) => readFileSync(r.path, 'utf8');

const CODE_BODY = '**Maintainer:** "No... it should not be individual programs. I was referring to the code."\n\n'
  + '**Decision:** Modularity is in the source code. A patch graph run at play time is not how shipped machines work.\n\n'
  + '**Why:** the first patch-run voice cost about nine times the hand-written one.';
const ONE_LOOP = { title: 'Modular means the code; a shipped machine compiles to one loop', summary: 'Blocks are source-level building pieces composed in Rust', body: CODE_BODY };
const ONE_EACH = {
  title: 'Move every instrument and effect onto the shared blocks, bit-identical, one program each',
  body: '**Maintainer:** "Fix it and they better be bit-identical after." Also: "What I was describing to you was a CODE STRUCTURE."\n\n**Decision:** Output is bit-identical.\n\n**Why:** reuse was the point.',
};

try {
  ok('a title clause his words do not hold is refused, and no decision is written', () => {
    const s = store();
    assert.throws(() => recordDecision(s.root, draft(ONE_LOOP)), /"a shipped machine compiles to one loop"[\s\S]*referring to the code/);
    assert.deepEqual(readdirSync(s.dir), []);
  });

  ok('a short title part is recorded with a mark that names it', () => {
    const text = written(recordDecision(store().root, draft(ONE_EACH)));
    assert.match(text, /^title: .*one program each \[not his words: Move every instrument and effect onto the shared blocks; one program each\]$/m);
  });

  ok('a sentence of the summary or the Decision his words do not hold is marked, the others are not', () => {
    const text = written(recordDecision(store().root, draft({ ...ONE_LOOP, title: 'Modular refers to the code, not individual programs' })));
    assert.match(text, /^title: Modular refers to the code, not individual programs$/m);
    assert.match(text, /^summary: Blocks are source-level building pieces composed in Rust \[not his words\]$/m);
    assert.match(text, /in the source code\. A patch graph run at play time is not how shipped machines work\. \[not his words\]\n/);
    assert.ok(text.includes('**Why:** the first patch-run voice cost about nine times the hand-written one.'), 'the Why is the writer\'s own');
  });

  ok('nothing is judged where he is not quoted, and a clause already named as the assistant\'s is left', () => {
    const body = '**Decision:** Blocks compose into a single compiled loop.\n\n**Why:** speed.';
    assert.equal(titleProblem('A shipped machine compiles to one loop', body), '');
    assert.deepEqual(unsupported('The assistant reads this as one compiled loop per machine.', CODE_BODY), []);
    assert.equal(marked(marked('Blocks compose in Rust source pieces.', CODE_BODY).text, CODE_BODY).clauses.length, 0, 'marked once');
  });

  ok('a proposal quoted with his answer supports what he approved', () => {
    const body = '**Maintainer:** asked "Shipped machines compile into one loop?", he said "Go for it."\n\n**Decision:** x.\n\n**Why:** y.';
    assert.equal(titleProblem('A shipped machine compiles to one loop', body), '');
    assert.match(maintainerQuotes(`${body}\n\n**Later:**\n> no loops at all`), /Go for it\. no loops at all/);
  });

  ok('a marked title is judged again when the body changes, and its mark follows the quotes', () => {
    const s = store();
    const { id, path } = recordDecision(s.root, draft(ONE_EACH));
    const later = (words) => reviseDecision(s.root, id, { draftText: `---\nstatus: accepted\n---\n\n${ONE_EACH.body}\n\n**Later:** "${words}"\n` });
    assert.ok(!later('Ship it.').changed.includes('title'));
    later('One program each is right.');
    assert.match(readFileSync(path, 'utf8'), /^title: .*one program each \[not his words: Move every instrument and effect onto the shared blocks\]$/m);
    later('One program each. Every instrument is on the shared blocks.');
    assert.match(readFileSync(path, 'utf8'), /^title: .*, one program each$/m);
  });

  ok('t revise judges a new title, summary or body, and leaves a status change alone', () => {
    const s = store();
    const { id, path } = recordDecision(s.root, draft({ title: 'Modular refers to the code', body: CODE_BODY }));
    assert.throws(() => reviseDecision(s.root, id, { draftText: '---\ntitle: A shipped machine compiles to one loop\n---\n' }), /t revise: the title states as ruled/);
    reviseDecision(s.root, id, { summary: 'Every machine becomes one compiled loop' });
    assert.match(readFileSync(path, 'utf8'), /^summary: Every machine becomes one compiled loop \[not his words\]$/m);
    writeFileSync(path, readFileSync(path, 'utf8').replace('title: Modular refers to the code', 'title: A shipped machine compiles to one loop'));
    assert.deepEqual(reviseDecision(s.root, id, { status: 'accepted' }).changed, ['status']);
    assert.throws(() => reviseDecision(s.root, id, { draftText: `---\nstatus: accepted\n---\n\n${CODE_BODY}\n` }), /the title states as ruled/);
  });
} finally {
  for (const d of dirs) rmSync(d, { recursive: true, force: true });
}
console.log(`decision-support: ${passed} passed`);
