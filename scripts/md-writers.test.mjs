#!/usr/bin/env node
// md-writers.test.mjs — the store writers write markdown (KIT-D188): `t notes` adds each entry as its own paragraph, a blank line
// after the one before, and `t decide` puts every bold label on its own paragraph. Run: node scripts/md-writers.test.mjs

import assert from 'node:assert/strict';
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { labelParagraphs } from './md-labels.mjs';
import { recordDecision } from './t-decide.mjs';
import { appendNotes } from './t-notes.mjs';
import { scaffoldNew } from './t.mjs';

process.env.KIT_USER = 'chris';
let passed = 0;
const ok = (name, fn) => { fn(); passed += 1; console.log(`  ok    ${name}`); };
const KIT_AI = join(dirname(fileURLToPath(import.meta.url)), '..', '.ai');
const root = mkdtempSync(join(tmpdir(), 'kit-md-writers-'));
const key = `Z${Math.random().toString(36).slice(2, 7).toUpperCase()}`;

try {
  for (const s of ['tickets', 'decisions']) mkdirSync(join(root, '.ai', s), { recursive: true });
  copyFileSync(join(KIT_AI, 'tickets', '_TEMPLATE.md'), join(root, '.ai', 'tickets', '_TEMPLATE.md'));
  writeFileSync(join(root, '.ai', 'config.yml'), `classifications:\n  bug: { routes_to: tickets, priority: high }\nstatuses:\n  flow: [todo, doing, review, done]\nuat:\n  default: none\nids:\n  key: "${key}"\n  pad: 3\n`);

  ok('t notes: each entry is its own paragraph, separated from the one before by a blank line', () => {
    const t = scaffoldNew(root, 'bug', 'notes paragraphs', { description: 'why' });
    appendNotes(root, t.id, 'first entry');
    appendNotes(root, t.id, 'second entry\nover two lines');
    appendNotes(root, t.id, 'third entry');
    const text = readFileSync(t.path, 'utf8');
    assert.match(text, /## Notes\n(?:.*\n)*?first entry\n\nsecond entry\nover two lines\n\nthird entry\n\n## History/);
  });

  ok('labelParagraphs: a label under text, and a label after a sentence on the same line, each start a paragraph; code and lone labels are left', () => {
    assert.equal(labelParagraphs('**Decision:** Ship it.\n**Why:** it is ready.'), '**Decision:** Ship it.\n\n**Why:** it is ready.');
    assert.equal(labelParagraphs('**Decision:** Ship it. **Maintainer:** "Do it." **Why:** ready.'), '**Decision:** Ship it.\n\n**Maintainer:** "Do it."\n\n**Why:** ready.');
    assert.equal(labelParagraphs('**Decision:** a\n\n**Why:** b\n'), '**Decision:** a\n\n**Why:** b\n');
    assert.equal(labelParagraphs('```\n**Why:** x\n**Why:** y\n```'), '```\n**Why:** x\n**Why:** y\n```');
    assert.equal(labelParagraphs('Use **bold:** inside a line.'), 'Use **bold:** inside a line.');
  });

  ok('t decide: a draft written as one run lands with each label on its own paragraph, the words unchanged', () => {
    const draft = '---\ntitle: Labels apart\nsource: chat\n---\n\n**Decision:** Ship it.\n**Why:** it is ready. **Relates:** other things.\n';
    const r = recordDecision(root, draft);
    const body = readFileSync(r.path, 'utf8').split('---\n').pop();
    assert.equal(body.trim(), '**Decision:** Ship it.\n\n**Why:** it is ready.\n\n**Relates:** other things.');
  });
  console.log(`${passed} passed`);
} finally {
  rmSync(root, { recursive: true, force: true });
}
