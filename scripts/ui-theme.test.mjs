// ui-theme.test.mjs — the web UI page sets its theme from an inline script in the head, before the module bundle loads (KIT-T1869).
// It reads ui/index.html, the source Vite serves and builds from. Run: node --test scripts/ui-theme.test.mjs

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { runInNewContext } from 'node:vm';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const UI = join(dirname(fileURLToPath(import.meta.url)), '..', 'ui');
const THEME_KEY = 'kit:theme';

function themeSetBy(script, stored, osDark, storageThrows = false) {
  const document = { documentElement: { dataset: {} } };
  const localStorage = { getItem(key) { if (storageThrows) throw new Error('blocked'); return key === THEME_KEY ? stored : null; } };
  runInNewContext(script, { document, localStorage, matchMedia: () => ({ matches: osDark }) });
  return document.documentElement.dataset.theme;
}

test('the page sets the theme from an inline script in the head, ahead of the module bundle', () => {
  const html = readFileSync(join(UI, 'index.html'), 'utf8');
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
