// Unit tests for the board lanes and the card sort.
import test from 'node:test';
import assert from 'node:assert/strict';
import {
  LANES, STATUS_LABELS, sortCards, leadMarker,
  planMove, moveTargets, sortDone, matchesFind,
  TYPE_FILTERS, DONE_WINDOW_HOURS, MOVE_TOAST_MS, DONE_EMPTY,
} from './lanes.mjs';

test('cards sort by the project priority order, then id numerically', () => {
  const out = sortCards(
    [
      { id: 'A-T10', priority: 'low' },
      { id: 'A-T9', priority: 'critical' },
      { id: 'A-T1000', priority: 'high' },
      { id: 'A-T999', priority: 'high' },
      { id: 'A-T2', priority: 'odd' },
    ],
    ['critical', 'high', 'medium', 'low'],
  );
  assert.deepEqual(out.map((t) => t.id), ['A-T9', 'A-T999', 'A-T1000', 'A-T10', 'A-T2']);
});

test('ids with different prefixes sort by prefix, then number', () => {
  const out = sortCards([{ id: 'KIT-T2', priority: 'high' }, { id: 'KIT-D10', priority: 'high' }, { id: 'KIT-D9', priority: 'high' }], ['high']);
  assert.deepEqual(out.map((t) => t.id), ['KIT-D9', 'KIT-D10', 'KIT-T2']);
});

test('an id with no trailing number sorts by text without throwing', () => {
  const out = sortCards([{ id: 'beta', priority: 'high' }, { id: 'A-T1', priority: 'high' }, { id: 'alpha', priority: 'high' }], ['high']);
  assert.deepEqual(out.map((t) => t.id), ['A-T1', 'alpha', 'beta']);
});

test('sorting leaves the input array untouched', () => {
  const input = [{ id: 'A-T2', priority: 'low' }, { id: 'A-T1', priority: 'high' }];
  sortCards(input, ['high', 'low']);
  assert.deepEqual(input.map((t) => t.id), ['A-T2', 'A-T1']);
});

test('lane words are the spec words', () => {
  assert.deepEqual(LANES.map((l) => l.label), ['To do', 'In progress', 'Waiting on you', 'Done']);
  assert.deepEqual(LANES.map((l) => l.status), ['todo', 'doing', 'review', 'done']);
});

test('status labels come from the lanes', () => {
  assert.deepEqual(STATUS_LABELS, { todo: 'To do', doing: 'In progress', review: 'Waiting on you', done: 'Done' });
});

test('only critical and high get a lead marker', () => {
  assert.deepEqual(['critical', 'high', 'medium', 'low'].map(leadMarker), ['critical', 'high', null, null]);
});

test('forward moves go straight; backward ones need a reason; Done takes and gives nothing', () => {
  assert.equal(planMove('todo', 'doing'), 'direct');
  assert.equal(planMove('doing', 'review'), 'direct');
  assert.equal(planMove('review', 'doing'), 'needs-reason');
  assert.equal(planMove('doing', 'todo'), 'needs-reason');
  assert.equal(planMove('review', 'done'), 'refused-done');
  assert.equal(planMove('done', 'doing'), 'refused-done');
  assert.equal(planMove('doing', 'doing'), 'none');
  assert.equal(planMove('superseded', 'doing'), 'none');
  assert.equal(planMove('doing', 'superseded'), 'none');
  assert.equal(planMove('done', 'done'), 'none');
});

test('the Move menu never offers Done', () => {
  assert.deepEqual(moveTargets('review').map((l) => l.status), ['todo', 'doing']);
  assert.deepEqual(moveTargets('todo').map((l) => l.status), ['doing', 'review']);
  assert.deepEqual(moveTargets('done'), []);
});

test('Done sorts newest close first and leaves the input untouched', () => {
  const input = [{ id: 'A-T1', closedAt: '2026-12-09T01:00:00Z' }, { id: 'A-T2', closedAt: '2026-12-09T05:00:00Z' }];
  assert.deepEqual(sortDone(input).map((t) => t.id), ['A-T2', 'A-T1']);
  assert.deepEqual(input.map((t) => t.id), ['A-T1', 'A-T2']);
});

test('a ticket with no close time sorts last in Done', () => {
  const out = sortDone([{ id: 'A-T1' }, { id: 'A-T2', closedAt: '2026-12-09T05:00:00Z' }]);
  assert.deepEqual(out.map((t) => t.id), ['A-T2', 'A-T1']);
});

test('find matches the id or title, ignoring case', () => {
  const t = { id: 'KIT-T1869', title: 'Web UI overhaul' };
  assert.equal(matchesFind(t, 'kit-t18'), true);
  assert.equal(matchesFind(t, 'OVERHAUL'), true);
  assert.equal(matchesFind(t, 'nope'), false);
  assert.equal(matchesFind(t, ''), true);
});

test('the window is 24 hours and the toast 4 seconds', () => {
  assert.equal(DONE_WINDOW_HOURS, 24);
  assert.equal(MOVE_TOAST_MS, 4000);
  assert.equal(DONE_EMPTY, 'Nothing closed in the last day');
});

test('type filters are the spec set', () => {
  assert.deepEqual(TYPE_FILTERS, ['all', 'bug', 'feature', 'tech-debt']);
});
