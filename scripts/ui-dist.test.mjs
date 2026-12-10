// ui-dist.test.mjs — the committed web UI build is never older than its sources (KIT-T291). The published runtime serves ui/dist
// as committed, so a source change without `npm run ui:build` ships the old UI. Run: node --test scripts/ui-dist.test.mjs

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { cpSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { runInNewContext } from 'node:vm';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { distIsStale, sourcesHash, writeDistHash } from './ui-sources.mjs';

const UI = join(dirname(fileURLToPath(import.meta.url)), '..', 'ui');

function copy() {
  const dir = mkdtempSync(join(tmpdir(), 'kit-ui-'));
  cpSync(join(UI, 'src'), join(dir, 'src'), { recursive: true });
  for (const f of ['index.html', 'package.json']) cpSync(join(UI, f), join(dir, f));
  mkdirSync(join(dir, 'dist'));
  return dir;
}

test('the committed ui/dist was built from the committed sources (run `npm run ui:build` and commit ui/dist when this fails)', () => {
  assert.equal(distIsStale(UI), false);
});

const THEME_KEY = 'kit:theme';

function themeSetBy(script, stored, osDark, storageThrows = false) {
  const document = { documentElement: { dataset: {} } };
  const localStorage = { getItem(key) { if (storageThrows) throw new Error('blocked'); return key === THEME_KEY ? stored : null; } };
  runInNewContext(script, { document, localStorage, matchMedia: () => ({ matches: osDark }) });
  return document.documentElement.dataset.theme;
}

test('the built page sets the theme from an inline script in the head, ahead of the module bundle', () => {
  const html = readFileSync(join(UI, 'dist', 'index.html'), 'utf8');
  const head = html.slice(0, html.indexOf('</head>'));
  const inline = [...head.matchAll(/<script>([\s\S]*?)<\/script>/g)];
  assert.equal(inline.length, 1, 'one inline script in the head');
  assert.ok(html.indexOf(inline[0][0]) < html.indexOf('type="module"'), 'the inline script comes before the module bundle');
  const script = inline[0][1];
  assert.equal(themeSetBy(script, 'dark', false), 'dark');
  assert.equal(themeSetBy(script, 'light', true), 'light');
  assert.equal(themeSetBy(script, null, true), 'dark');
  assert.equal(themeSetBy(script, null, false), 'light');
  assert.equal(themeSetBy(script, 'system', true), 'dark');
  assert.equal(themeSetBy(script, 'sepia', true), 'dark', 'an unknown stored value means system');
  assert.equal(themeSetBy(script, 'dark', false, true), 'light', 'blocked storage means system');
});

test('a changed source makes the build stale, a rebuild clears it, line endings do not matter', () => {
  const dir = copy();
  try {
    writeDistHash(dir);
    assert.equal(distIsStale(dir), false);
    const page = join(dir, 'src', 'App.tsx');
    const text = readFileSync(page, 'utf8');
    writeFileSync(page, text.replace(/\r?\n/g, '\r\n'));
    assert.equal(distIsStale(dir), false, 'CRLF is the same source');
    writeFileSync(page, `${text}\n// changed\n`);
    assert.equal(distIsStale(dir), true);
    writeDistHash(dir);
    assert.equal(distIsStale(dir), false);
  } finally { rmSync(dir, { recursive: true, force: true }); }
});

test('a missing fingerprint is stale, and a test file under src does not count', () => {
  const dir = copy();
  try {
    assert.equal(distIsStale(dir), true);
    const before = sourcesHash(dir);
    writeFileSync(join(dir, 'src', 'lib', 'extra.test.mjs'), 'x');
    assert.equal(sourcesHash(dir), before);
  } finally { rmSync(dir, { recursive: true, force: true }); }
});
