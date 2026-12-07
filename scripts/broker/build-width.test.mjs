// build-width.test.mjs — a build asks for the cores it can use, not the width of its cargo config (KIT-T1789).

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { FEW_CRATES, SMALL_MAX, SMALL_MIN, WIDTH_ENV, targetIsCold, widthFor, widthMode } from './build-width.mjs';

const REQUESTED = 24;

test('a warm build of one to three crates asks for the small minimum', () => {
  assert.equal(widthFor({ requested: REQUESTED, crates: 1, cold: false, mode: 'scope' }), SMALL_MIN);
  assert.equal(widthFor({ requested: REQUESTED, crates: 3, cold: false, mode: 'scope' }), SMALL_MIN);
});

test('a warm build of more crates asks for as many cores as crates, up to the small maximum', () => {
  assert.equal(widthFor({ requested: REQUESTED, crates: 5, cold: false, mode: 'scope' }), 5);
  assert.equal(widthFor({ requested: REQUESTED, crates: FEW_CRATES, cold: false, mode: 'scope' }), SMALL_MAX);
});

test('a build of many crates, a cold folder and an unknown scope keep the full request', () => {
  assert.equal(widthFor({ requested: REQUESTED, crates: FEW_CRATES + 1, cold: false, mode: 'scope' }), REQUESTED);
  assert.equal(widthFor({ requested: REQUESTED, crates: 2, cold: true, mode: 'scope' }), REQUESTED);
  assert.equal(widthFor({ requested: REQUESTED, crates: 0, cold: false, mode: 'scope' }), REQUESTED);
  assert.equal(widthFor({ requested: REQUESTED, crates: undefined, cold: false, mode: 'scope' }), REQUESTED);
});

test('the full switch restores the old width, and a smaller request is never raised', () => {
  assert.equal(widthFor({ requested: REQUESTED, crates: 1, cold: false, mode: 'full' }), REQUESTED);
  assert.equal(widthFor({ requested: 2, crates: 3, cold: false, mode: 'scope' }), 2);
});

test('an explicit -j on the command line is honoured as written', () => {
  assert.equal(widthFor({ requested: 6, crates: 1, cold: false, mode: 'scope', explicit: true }), 6);
});

test('widthMode: sized by scope by default; the env var or the budget config switches to full; the env var wins', () => {
  const dir = mkdtempSync(join(tmpdir(), 'build-width-'));
  try {
    const none = join(dir, 'none.json');
    const full = join(dir, 'full.json');
    writeFileSync(full, JSON.stringify({ width: 'full' }));
    process.env.CLAUDE_KIT_BUILD_BUDGET_FILE = none;
    assert.equal(widthMode({}), 'scope');
    assert.equal(widthMode({ [WIDTH_ENV]: 'full' }), 'full');
    process.env.CLAUDE_KIT_BUILD_BUDGET_FILE = full;
    assert.equal(widthMode({}), 'full');
    assert.equal(widthMode({ [WIDTH_ENV]: 'scope' }), 'scope');
  } finally {
    delete process.env.CLAUDE_KIT_BUILD_BUDGET_FILE;
    rmSync(dir, { recursive: true, force: true });
  }
});

test('targetIsCold: a folder with no compiled dependencies is cold, one with a debug or release deps folder is warm', () => {
  const dir = mkdtempSync(join(tmpdir(), 'build-cold-'));
  try {
    assert.equal(targetIsCold(join(dir, 'missing')), true);
    mkdirSync(join(dir, 'a', 'debug', 'deps'), { recursive: true });
    mkdirSync(join(dir, 'b', 'release', 'deps'), { recursive: true });
    mkdirSync(join(dir, 'c'), { recursive: true });
    assert.deepEqual(['a', 'b', 'c'].map((n) => targetIsCold(join(dir, n))), [false, false, true]);
    assert.equal(targetIsCold(''), true);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});
