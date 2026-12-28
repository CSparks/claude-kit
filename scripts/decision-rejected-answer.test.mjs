#!/usr/bin/env node
// decision-rejected-answer.test.mjs — an answer that rejects its question is never recorded as a ruling (KIT-T2519).
// Run: node scripts/decision-rejected-answer.test.mjs

import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { rejectionIn } from '../hooks/lib/answer-rejections.mjs';
import { recordDecision } from './t-decide.mjs';

const cases = JSON.parse(readFileSync(new URL('../hooks/answer-rejections-cases.json', import.meta.url), 'utf8'));
const [MUDDLED] = cases.rejects;
let passed = 0;
const ok = (name, fn) => { fn(); passed++; console.log(`  ok    ${name}`); };

const root = mkdtempSync(join(tmpdir(), 'kit-rejected-answer-'));
const dir = join(root, '.ai', 'decisions');
const key = `Z${Math.random().toString(36).slice(2, 7).toUpperCase()}`;
mkdirSync(dir, { recursive: true });
writeFileSync(join(root, '.ai', 'config.yml'), `ids:\n  key: "${key}"\n  pad: 3\n`);

const maintainer = (said) => `Questionnaire 2026-12-26. Which songs get the new playing: "${said}" May one writer change both folders: "(Recommended) Yes".`;
const draft = (said, extra = '') => `---\ntitle: strum and legato\nsource: questionnaire 2026-12-26\n---\n\n**Maintainer:** ${said}\n\n**Decision:** One writer may change both folders.\n\n**Why:** asked.\n${extra}`;
const refused = (text) => assert.throws(() => recordDecision(root, text), /rejects its question/);

try {
  ok('each answer that rejects its question is told from each that rules', () => {
    assert.deepEqual(cases.rejects.filter((c) => !rejectionIn(c)), []);
    assert.deepEqual(cases.rules.filter((c) => rejectionIn(c)), []);
  });

  ok('the muddled answer is refused whatever instruction follows it, quoted either way, and mints nothing', () => {
    refused(draft(maintainer(MUDDLED)));
    refused(draft(`\n> ${MUDDLED}`));
    assert.deepEqual(readdirSync(dir), []);
  });

  ok('negative: an empty mark, unquoted words and a second rejecting answer do not clear it', () => {
    for (const mark of ['[re-asked: ]', '[re-asked: ""]', '[re-asked: he agreed]', '[re-asked: "I don\'t understand the question."]', '[not-ruled: ]']) refused(draft(maintainer(MUDDLED), `\n${mark}\n`));
    refused(draft(`${maintainer(MUDDLED)} [re-asked: "I need more details."]`));
    assert.deepEqual(readdirSync(dir), []);
  });

  ok('the answer to the question asked again, or a note of what stays open, records it', () => {
    assert.ok(recordDecision(root, draft(maintainer(MUDDLED), '\n[re-asked: "Off unless the genre asks for it."]\n')).id);
    assert.ok(recordDecision(root, draft(maintainer(MUDDLED), '\n[not-ruled: which songs strum]\n')).id);
  });

  ok('only his quoted words are judged', () => {
    assert.ok(recordDecision(root, draft('"Use it wherever it makes sense."', '\n**Relates:** an answer such as "this question makes no sense" is asked again.\n')).id);
  });
} finally {
  rmSync(root, { recursive: true, force: true });
}
console.log(`decision-rejected-answer: ${passed} passed, 0 failed`);
