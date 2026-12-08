#!/usr/bin/env node
// ticket-title: a stored title that is the cut-off beginning of the body's first paragraph is shown as the body's first sentence;
// every other title is shown as stored.
// Run: node scripts/ticket-title.test.mjs

import assert from 'node:assert/strict';
import { shownTitle } from './ticket-title.mjs';

let fail = 0;
const t = (name, fn) => { try { fn(); console.log(`  ok    ${name}`); } catch (e) { fail += 1; console.log(`  FAIL  ${name}\n        ${e.message}`); } };

const SENTENCE = "The cargo wrapper calls itself without end and uses up the machine's memory.";
const REST = ' 2026-12-07 22:57 to 23:03, road-generator: `cargo test -p road-generator --test walk_range --no-run` became a chain of about 1,800 processes.';
const BODY = `## Description\n${SENTENCE}${REST}\n\nkit-bug-shape: x\n`;
const CUT = `${SENTENCE}${REST}`.slice(0, 140);

t('a title cut in the middle of a word is shown as the first sentence of the body', () => {
  assert.equal(CUT.length, 140);
  assert.equal(shownTitle(CUT, BODY), SENTENCE);
});

t('a title cut at a word with an ellipsis is shown the same way', () => {
  assert.equal(shownTitle(`${CUT.slice(0, 130).replace(/\s\S*$/, '')}…`, BODY), SENTENCE);
});

t('a title that is not a beginning of the body stays as stored', () => {
  const other = 'A long title written by hand that says something different from the body and runs on well past one hundred characters in all';
  assert.equal(shownTitle(other, BODY), other);
});

t('a short title that begins the body stays as stored', () => {
  assert.equal(shownTitle('Fix the gate', '## Description\nFix the gate because it blocks every reply. More.\n'), 'Fix the gate');
});

t('a title that is the whole first paragraph stays as stored', () => {
  assert.equal(shownTitle(SENTENCE.repeat(2), `## Description\n${SENTENCE.repeat(2)}\n`), SENTENCE.repeat(2));
});

t('a body that starts with a byte-order mark or no heading still gives its first sentence', () => {
  assert.equal(shownTitle(CUT, `﻿${SENTENCE}${REST}\n`), SENTENCE);
});

process.exit(fail ? 1 : 0);
