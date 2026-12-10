// Unit tests for the board lanes and the card sort.
import test from 'node:test';
import assert from 'node:assert/strict';
import { LANES, STATUS_LABELS, sortCards, leadMarker } from './lanes.mjs';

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
