// ui-note-entries.test.mjs — noteEntries turns a ticket's Notes into separate entries, with the author and date split off as a label.
// Run: node --test server/ui-note-entries.test.mjs

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { noteEntries } from '../ui/src/lib/noteEntries.mjs';

test('each line is its own entry and a leading author and date becomes the label', () => {
  const entries = noteEntries('Chris 2026-11-13 (decision RDG-D046): The streets and highways share one model.\nChecked as possible duplicates: RDG-T015');
  assert.equal(entries.length, 2);
  assert.deepEqual(entries[0], { label: 'Chris 2026-11-13 (decision RDG-D046)', body: 'The streets and highways share one model.' });
  assert.deepEqual(entries[1], { label: '', body: 'Checked as possible duplicates: RDG-T015' });
});

test('list items, indented lines and fenced code stay inside the entry they follow', () => {
  const entries = noteEntries('Plan:\n- one\n- two\n```\nnot a new entry\n```\n\nNext entry');
  assert.equal(entries.length, 2);
  assert.equal(entries[0].body, 'Plan:\n- one\n- two\n```\nnot a new entry\n```');
  assert.equal(entries[1].body, 'Next entry');
});

test('empty notes give no entries', () => {
  assert.deepEqual(noteEntries(''), []);
  assert.deepEqual(noteEntries('\n\n'), []);
});
