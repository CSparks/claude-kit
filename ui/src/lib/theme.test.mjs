// Unit tests for the theme choice parser and resolver.
import test from 'node:test';
import assert from 'node:assert/strict';
import { THEME_KEY, parseThemeChoice, resolveTheme } from './theme.mjs';

test('system follows the OS; explicit choices win', () => {
  assert.equal(resolveTheme('system', true), 'dark');
  assert.equal(resolveTheme('system', false), 'light');
  assert.equal(resolveTheme('light', true), 'light');
  assert.equal(resolveTheme('dark', false), 'dark');
});

test('an unknown stored value is System', () => {
  for (const v of [null, '', 'blue', 3]) assert.equal(parseThemeChoice(v), 'system');
});

test('known values parse to themselves', () => {
  for (const v of ['light', 'dark', 'system']) assert.equal(parseThemeChoice(v), v);
  assert.equal(THEME_KEY, 'kit:theme');
});
