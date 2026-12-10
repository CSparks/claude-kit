// move-refusal.test.mjs — a refused status move writes nothing: sending a ticket with recorded landed commits
// back to todo answers 400, and closing a uat-required ticket answers 403; each leaves the ticket file
// byte-identical (no comment, no mention).
// Run: node --test server/move-refusal.test.mjs

import { test, after } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { startApiFixture } from './api-fixture.mjs';

const doc = (n, status, history) => ({
  file: `MRF-T00${n}-t${n}.md`,
  text: `---\nid: MRF-T00${n}\ntitle: ticket ${n}\ntype: feature\nstatus: ${status}\npriority: high\n---\n\n## Description\nt${n}\n\n## Notes\nprogress so far.\n\n## History\n- [2026-01-01 09:00] (created) feature — t${n}\n${history}\n`,
});

const fx = await startApiFixture({
  key: 'MRF',
  tickets: [
    doc(1, 'doing', '- [2026-01-02 10:00] (landed) abc1234 first slice'),
    doc(2, 'doing', ''),
    doc(3, 'doing', ''),
  ],
});
after(() => fx.stop());

const fileOf = (n) => join(fx.root, '.ai', 'tickets', `MRF-T00${n}-t${n}.md`);
const move = (n) => fx.post(`/api/projects/MRF/tickets/MRF-T00${n}/status`, { status: 'todo', comment: 'needs another pass' });

test('a send-back to todo of a ticket with landed commits is a 400 and writes nothing', async () => {
  const before = readFileSync(fileOf(1), 'utf8');
  const r = await move(1);
  assert.equal(r.status, 400);
  assert.match(r.body.error.message, /landed commit/);
  assert.equal(readFileSync(fileOf(1), 'utf8'), before);
});

test('a done move with a comment in a uat-required project is a 403 and writes nothing', async () => {
  const before = readFileSync(fileOf(3), 'utf8');
  const r = await fx.post('/api/projects/MRF/tickets/MRF-T003/status', { status: 'done', comment: 'shipped' });
  assert.equal(r.status, 403);
  assert.match(r.body.error.message, /uat=required/);
  assert.equal(readFileSync(fileOf(3), 'utf8'), before);
});

test('a send-back to todo of a ticket with no landed commits still lands its comment', async () => {
  const r = await move(2);
  assert.equal(r.status, 200);
  assert.match(readFileSync(fileOf(2), 'utf8'), /needs another pass/);
});
