#!/usr/bin/env node
// Tests for validateMove: every refusal setStatus can raise is raised by validateMove first, so a
// caller can check the whole move before it writes anything.
// Run: node scripts/t-status-validate.test.mjs

import { mkdtempSync, mkdirSync, writeFileSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import assert from 'node:assert/strict';

const tmp = mkdtempSync(join(tmpdir(), 'kit-validate-'));
process.env.CLAUDE_KIT_DB = join(tmp, 'workflow.db');
process.env.CLAUDE_KIT_REGISTRY = join(tmp, 'no-registry.json');

const { setStatus, validateMove } = await import('./t/status.mjs');

const CONFIG = `statuses:
  flow: [todo, doing, review, done]
  human_only: [done]
  off_board: [superseded]
uat:
  default: required
ids:
  key: "VAL"
  prefix: "VAL-T"
  pad: 3
`;
const ID = 'VAL-T001';

const root = join(tmp, 'p');
mkdirSync(join(root, '.ai', 'tickets'), { recursive: true });
writeFileSync(join(root, '.ai', 'config.yml'), CONFIG);
const file = join(root, '.ai', 'tickets', `${ID}.md`);
writeFileSync(file, `---\nid: ${ID}\ntitle: t\ntype: feature\nstatus: doing\npriority: high\nlabels: []\nlinks: []\n---\n\n## Description\nbody\n\n## Notes\nso far.\n\n## History\n- [2026-01-01 09:00] (created) feature — t\n- [2026-01-02 10:00] (landed) abc1234 first slice\n`);

let pass = 0;
let fail = 0;
function test(name, fn) {
  try { fn(); pass++; console.log(`  ok    ${name}`); } catch (e) { fail++; console.log(`  FAIL  ${name}\n        ${e.message}`); }
}

const REFUSALS = [
  ['an unknown status', 'bogus', {}, /not a known status/],
  ['a done close in a uat-required project without --human', 'done', {}, /uat=required/],
  ['a landed-commits move to todo', 'todo', {}, /landed commit/],
  ['a malformed --fixed-commit', 'review', { fixedCommit: 'nope!' }, /is not a sha/],
  ['--lapsed on a move that is not review to done', 'done', { lapsed: true }, /review → done/],
];

for (const [name, state, opts, message] of REFUSALS) {
  test(`${name}: validateMove and setStatus refuse with one message, the file is untouched`, () => {
    const before = readFileSync(file, 'utf8');
    assert.throws(() => validateMove(root, ID, state, opts), message);
    assert.throws(() => setStatus(root, ID, state, opts), message);
    assert.equal(readFileSync(file, 'utf8'), before);
  });
}

test('an allowed move passes validateMove and lands through setStatus', () => {
  assert.doesNotThrow(() => validateMove(root, ID, 'review', {}));
  assert.equal(setStatus(root, ID, 'review', {}).to, 'review');
});

rmSync(tmp, { recursive: true, force: true });
console.log(`\n${pass} passed, ${fail} failed`);
process.exit(fail ? 1 : 0);
