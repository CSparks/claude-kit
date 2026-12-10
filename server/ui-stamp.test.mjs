// ui-stamp.test.mjs — friendlyStamp turns the store's local stamps into short labels a person reads at a glance.
// Run: node --test server/ui-stamp.test.mjs

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { friendlyStamp } from '../ui/src/lib/stamp.mjs';

const NOW = new Date(2026, 11, 10, 18, 0);
const say = (stamp) => friendlyStamp(stamp, NOW, 'en-US');

test('today and yesterday read as words with the time', () => {
  assert.equal(say('2026-12-10 15:36'), 'Today 3:36 PM');
  assert.equal(say('2026-12-09 09:05'), 'Yesterday 9:05 AM');
});

test('an older stamp this year reads as month and day; an older year adds the year', () => {
  assert.equal(say('2026-12-08 15:36'), 'Dec 8, 3:36 PM');
  assert.equal(say('2025-11-02T07:00'), 'Nov 2, 2025, 7:00 AM');
});

test('a date-only stamp carries no time; one it cannot read comes back as given', () => {
  assert.equal(say('2026-12-08'), 'Dec 8');
  assert.equal(say('sometime'), 'sometime');
  assert.equal(say(''), '');
});
