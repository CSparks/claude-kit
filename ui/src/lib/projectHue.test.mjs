// Unit tests for the per-project hue.
import test from 'node:test';
import assert from 'node:assert/strict';
import { projectHue, projectColor } from './projectHue.mjs';

test('a key always gets the same hue in 0..359', () => {
  assert.equal(projectHue('AB'), projectHue('AB'));
  assert.ok(projectHue('ZZZZ') < 360);
  assert.match(projectColor('AB'), /^hsl\(\d+ 62% 52%\)$/);
});

test('the hue folds each char code as h = (h * 31 + code) % 360', () => {
  assert.equal(projectHue('A'), 65);
  assert.equal(projectHue('AB'), (65 * 31 + 66) % 360);
  assert.equal(projectColor('A'), 'hsl(65 62% 52%)');
});
