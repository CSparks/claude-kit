#!/usr/bin/env node
// md-census.test.mjs — the census counts a wall by the numbers (KIT-D188): a paragraph over 600 characters, or a section over 800
// characters with no blank line, no list and no heading; it ranks worst first and counts per project and type.
// Run: node scripts/md-census.test.mjs

import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { measureBody } from './md-measure.mjs';

let passed = 0;
const ok = (name, fn) => { fn(); passed += 1; console.log(`  ok    ${name}`); };
const words = (n) => Array.from({ length: n }, () => 'word').join(' ');

ok('measure: a paragraph over 600 characters is a wall, one at 600 or under is not', () => {
  assert.equal(measureBody(`${words(130)}\n\nshort`).wall, true);
  assert.equal(measureBody(`${'x'.repeat(600)}\n\nshort`).wall, false);
  assert.equal(measureBody(`${'x'.repeat(601)}`).longestParagraph, 601);
});

ok('measure: over 800 characters with no blank line is a wall; the same text with blank lines or as a list is not', () => {
  const lines = Array.from({ length: 12 }, () => words(14)).join('\n');
  assert.equal(measureBody(lines).wall, true);
  assert.equal(measureBody(lines.replace(/\n/g, '\n\n')).wall, false);
  assert.equal(measureBody(lines.replace(/^/gm, '- ')).wall, false);
  assert.equal(measureBody(`${lines.split('\n').slice(0, 6).join('\n')}\n\n${lines.split('\n').slice(6).join('\n')}`).wall, false);
});

ok('measure: standard sections divide the body, History-free comments and code do not count, structure is reported', () => {
  const body = `## Description\n${words(80)}\n\n## Plan\n1. one\n2. two\n\n## Notes\n<!-- ${words(300)} -->\n\n**Why:** short\n\n\`\`\`\n${words(300)}\n\`\`\`\n`;
  const m = measureBody(body);
  assert.equal(m.wall, false);
  assert.deepEqual([m.listItems, m.labelLines, m.structured], [2, 1, true]);
  assert.equal(measureBody(words(40)).structured, false);
});

const { buildCensus } = await import('./md-census.mjs');
const root = mkdtempSync(join(tmpdir(), 'kit-md-census-'));
const repo = join(root, 'repo');
const reg = join(root, 'registry.json');
process.env.CLAUDE_KIT_REGISTRY = reg;
try {
  mkdirSync(join(repo, '.ai', 'decisions'), { recursive: true });
  mkdirSync(join(repo, '.ai', 'tickets', 'archive'), { recursive: true });
  writeFileSync(join(repo, '.ai', 'config.yml'), 'ids:\n  key: "ZC"\n  pad: 3\n');
  const item = (path, id, body) => writeFileSync(join(repo, '.ai', path), `---\nid: ${id}\ntitle: t\n---\n\n${body}\n\n## History\n- [2026-12-10 10:00] (created) x ${words(300)}\n`);
  item('decisions/ZC-D001-a.md', 'ZC-D001', `**Decision:** ${words(150)}`);
  item('decisions/ZC-D002-b.md', 'ZC-D002', `**Decision:** ${words(200)}`);
  item('decisions/ZC-D003-c.md', 'ZC-D003', '**Decision:** short\n\n**Why:** short');
  item('tickets/archive/ZC-T001-d.md', 'ZC-T001', `## Description\n${words(30)}`);
  writeFileSync(reg, JSON.stringify({ projects: { demo: repo } }));

  ok('census: walls ranked worst first, counts per type, History never measured, an archived ticket counted', () => {
    const report = buildCensus('demo');
    assert.deepEqual(report.worklist.map((w) => [w.rank, w.id]), [[1, 'ZC-D002'], [2, 'ZC-D001']]);
    assert.deepEqual(report.projects.demo.byType.decision, { total: 3, walls: 2, unstructured: 2 });
    assert.deepEqual(report.projects.demo.byType.ticket, { total: 1, walls: 0, unstructured: 1 });
    assert.equal(report.projects.demo.total, 4);
    assert.throws(() => buildCensus('missing'), /not a registered project/);
  });
  console.log(`${passed} passed`);
} finally {
  rmSync(root, { recursive: true, force: true });
}
