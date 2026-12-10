// Unit tests for the project-tab state transitions.
import test from 'node:test';
import assert from 'node:assert/strict';
import { initialTabs, withActive, openTab, togglePin, closeTab, orderedTabs } from './tabState.mjs';

test('refresh keeps only pinned tabs', () => assert.deepEqual(initialTabs(['A', 'B']), { open: ['A', 'B'], pinned: ['A', 'B'] }));

test('a pinned key stored twice opens one tab', () => {
  assert.deepEqual(initialTabs(['A', 'B', 'A']), { open: ['A', 'B'], pinned: ['A', 'B'] });
  assert.deepEqual(orderedTabs(initialTabs(['A', 'A'])), [{ key: 'A', pinned: true }]);
});

test('closing a key that is not open changes nothing and stays put', () => {
  const s = { open: ['A'], pinned: ['A'] };
  const r = closeTab(s, 'Z', 'A');
  assert.equal(r.state, s);
  assert.equal(r.goTo, undefined);
});

test('a deep link opens its project once', () => {
  const s = withActive(initialTabs(['A']), 'C');
  assert.deepEqual(s.open, ['A', 'C']);
  assert.equal(withActive(s, 'C'), s);
});

test('no active project changes nothing', () => {
  const s = initialTabs(['A']);
  assert.equal(withActive(s, null), s);
});

test('pinned tabs sort first', () => assert.deepEqual(orderedTabs({ open: ['C', 'A', 'B'], pinned: ['B'] }).map((t) => t.key), ['B', 'C', 'A']));

test('orderedTabs flags the pinned ones', () =>
  assert.deepEqual(orderedTabs({ open: ['C', 'B'], pinned: ['B'] }), [{ key: 'B', pinned: true }, { key: 'C', pinned: false }]));

test('closing the active tab goes to its neighbor, the last one to Home', () => {
  assert.equal(closeTab({ open: ['A', 'B', 'C'], pinned: [] }, 'B', 'B').goTo, 'C');
  assert.equal(closeTab({ open: ['A', 'B'], pinned: [] }, 'B', 'B').goTo, 'A');
  assert.equal(closeTab({ open: ['A'], pinned: [] }, 'A', 'A').goTo, null);
  assert.equal(closeTab({ open: ['A', 'B'], pinned: [] }, 'A', 'B').goTo, undefined);
});

test('the neighbor follows display order, pinned first', () => {
  const s = { open: ['A', 'B', 'C'], pinned: ['C'] };
  assert.equal(closeTab(s, 'C', 'C').goTo, 'A');
});

test('closing a pinned tab keeps the pin, so it returns after a refresh', () => {
  const { state } = closeTab({ open: ['A'], pinned: ['A'] }, 'A', null);
  assert.deepEqual(state, { open: [], pinned: ['A'] });
  assert.deepEqual(initialTabs(state.pinned).open, ['A']);
});

test('unpin then close removes it for good', () => {
  const s = togglePin({ open: ['A'], pinned: ['A'] }, 'A');
  assert.deepEqual(initialTabs(closeTab(s, 'A', null).state.pinned).open, []);
});

test('pinning a closed tab opens it; openTab is idempotent', () => {
  const s = togglePin({ open: [], pinned: [] }, 'A');
  assert.deepEqual(s, { open: ['A'], pinned: ['A'] });
  assert.equal(openTab(s, 'A'), s);
  assert.deepEqual(openTab(s, 'B').open, ['A', 'B']);
});
