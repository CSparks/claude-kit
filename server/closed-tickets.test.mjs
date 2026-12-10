// closed-tickets.test.mjs — GET /api/projects/:key/tickets?closedWithinHours=N adds the tickets closed in the
// last N hours (archived or not) with closedAt in UTC; the window is read from the cache, never a timer.
// Run: node --test server/closed-tickets.test.mjs

import { test, after } from 'node:test';
import assert from 'node:assert/strict';
import { startApiFixture } from './api-fixture.mjs';

const stampAt = (ms) => { const iso = new Date(ms).toISOString(); return `${iso.slice(0, 10)} ${iso.slice(11, 16)}`; };
const stampAgo = (hours) => stampAt(Date.now() - hours * 3600e3);

const closeLine = (stamp) => `- [${stamp}] (status) review → done`;
const ticket = (n, { status, history = [] }) => ({
  file: `${status === 'done' && n !== 4 ? 'archive/' : ''}CLS-T00${n}-t${n}.md`,
  text: `---\nid: CLS-T00${n}\ntitle: ticket ${n}\ntype: feature\nstatus: ${status}\npriority: high\n---\n\n## Description\nt${n}\n\n## History\n- [2026-01-01 09:00] (created) feature — t${n}\n${history.join('\n')}\n`,
});

const fx = await startApiFixture({
  key: 'CLS',
  tickets: [
    ticket(1, { status: 'todo' }),
    ticket(2, { status: 'done', history: [closeLine(stampAgo(1))] }),
    ticket(3, { status: 'done', history: [closeLine(stampAgo(30))] }),
    ticket(4, { status: 'done' }),
    ticket(5, { status: 'doing', history: [closeLine(stampAgo(2)), `- [${stampAgo(1)}] (status) done → doing`] }),
    ticket(6, { status: 'done', history: [closeLine(stampAgo(50)), closeLine(stampAgo(3))] }),
    ticket(7, { status: 'done', history: [closeLine('2026-01-02 12:30')] }),
    ticket(8, { status: 'done', history: [closeLine('2026-01-02 12:29')] }),
  ],
});
const { withCache, fetchClosedTickets } = await import('./services/cache-read.mjs');
const { windowStart, closedAtIso } = await import('./services/closed-window.mjs');

after(() => fx.stop());

const get = fx.get;
const ids = (r) => r.body.data.map((t) => t.id);
const WINDOW = '/api/projects/CLS/tickets?closedWithinHours=24';

test('without the window the list is unchanged', async () => assert.deepEqual(ids(await get('/api/projects/CLS/tickets')), ['CLS-T001', 'CLS-T004', 'CLS-T005']));
test('closedWithinHours=24 adds what closed in the last 24 hours, with closedAt in UTC', async () => {
  const r = await get(WINDOW);
  assert.deepEqual(ids(r), ['CLS-T001', 'CLS-T002', 'CLS-T005', 'CLS-T006']);
  assert.match(r.body.data.find((t) => t.id === 'CLS-T002').closedAt, /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:00Z$/);
  assert.equal(r.body.meta.closedWithinHours, 24);
});
test('a reopened ticket sits in its lane, not Done', async () => {
  const t5 = (await get(WINDOW)).body.data.find((t) => t.id === 'CLS-T005');
  assert.equal(t5.status, 'doing'); assert.equal(t5.closedAt, undefined);
});
test('a done ticket with no close event is left out', async () => assert.ok(!ids(await get(WINDOW)).includes('CLS-T004')));
test('the latest close counts', async () => {
  const t6 = (await get(WINDOW)).body.data.find((t) => t.id === 'CLS-T006');
  assert.ok(Math.abs(Date.parse(t6.closedAt) - (Date.now() - 3 * 3600e3)) < 2 * 60e3);
});
test('the status filter applies to the merged list', async () => {
  assert.deepEqual(ids(await get(`${WINDOW}&status=done`)), ['CLS-T002', 'CLS-T006']);
});
test('the window edge is inclusive to the minute', async () => {
  const rows = await withCache(fx.config, (h) => fetchClosedTickets(h, 'CLS', '2026-01-02T12:30'));
  assert.ok(rows.some((r) => r.id === 'CLS-T007')); assert.ok(!rows.some((r) => r.id === 'CLS-T008'));
});
test('a bad window is a 400', async () => { for (const v of ['0', '169', '1.5', 'x']) assert.equal((await get(`/api/projects/CLS/tickets?closedWithinHours=${v}`)).status, 400); });
test('windowStart and closedAtIso', () => { assert.equal(windowStart(new Date('2026-12-09T12:30:45Z'), 24), '2026-12-08T12:30'); assert.equal(closedAtIso('2026-12-08'), '2026-12-08T00:00:00Z'); assert.equal(closedAtIso('2026-12-08T12:30'), '2026-12-08T12:30:00Z'); });
