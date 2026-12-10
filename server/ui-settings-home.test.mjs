// ui-settings-home.test.mjs — the Settings tab and the Home start page, opened in a real headless browser against a filled test
// store: five cards in one, two or three columns, a rename that shows on the tab and the head at once, the pin switch, Home's
// panels in as many 340px columns as fit with each head opening its project tab, no project code on a page, and amber nowhere.
// The store: AYD (alpha-yard) and BWK (beta-works), each with one ticket in progress and one waiting in review.
// Run: node --test server/ui-settings-home.test.mjs

import { test, before, after } from 'node:test';
import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { findBrowser, renderPage, renderWidths } from './browser-dom.mjs';
import { AMBER_ALLOWED, amberOutside, assertNoOverflow, layoutProbe } from './layout-probe.mjs';
import { click, clickText, typeInto, waitForPath, waitForText } from './page-actions.mjs';
import { startServer } from './test-server.mjs';
import { writeUiStore } from './ui-fixture.mjs';

const base = mkdtempSync(join(tmpdir(), 'kit-sh-'));
const home = join(base, 'home');
mkdirSync(home, { recursive: true });
process.env.CLAUDE_HOME = home;
delete process.env.KIT_USER;

const PAGE_LIMIT_MS = 40000;
const PROJECTS = [
  { folder: 'alpha-yard', key: 'AYD', displayName: 'Alpha Yard', types: ['bug', 'feature'], tickets: [{ status: 'doing' }, { status: 'review' }] },
  { folder: 'beta-works', key: 'BWK', displayName: 'Beta Works', tickets: [{ status: 'doing' }, { status: 'review' }] },
];
const TICKET_ID = /\b[A-Z]{2,5}-[TDQN]\d+\b/g;
const NARROW = 390;
const MIDDLE = 1000;
const WIDE = 1500;
const DISPLAY_NAME_MAX = 48;
const PINNED_KEY = 'kit:pinned-project-tabs';
const NO_PINS = `localStorage.removeItem('${PINNED_KEY}')`;

let server;
const url = (path) => server.url(path);

before(async () => {
  server = await startServer({ base, registry: writeUiStore(base, PROJECTS) });
});
after(async () => {
  await server.stop();
  try { rmSync(base, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 }); } catch { /* the server's files may still be closing */ }
});

const browser = findBrowser();
const page = (path, opts) => renderPage(browser, url(path), { limitMs: PAGE_LIMIT_MS, ...opts });
const noCodes = (text, label) => {
  const stripped = text.replace(TICKET_ID, '');
  for (const { key } of PROJECTS) assert.doesNotMatch(stripped, new RegExp(`\\b${key}\\b`), `${label} shows the code ${key} outside a ticket id`);
};
const rename = (key, displayName) => fetch(url(`/api/projects/${key}`), { method: 'PATCH', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ displayName }) });

const NAMES = "[document.querySelector('.ptab.active .nm').textContent, document.querySelector('.phead h1').textContent]";
const PINS = `JSON.parse(localStorage.getItem('${PINNED_KEY}') || '[]')`;
const SWITCH = "(() => { const s = document.querySelector('.sw'); return [s.textContent.trim(), s.getAttribute('aria-checked'), s.classList.contains('on')]; })()";

test('settings: five cards, a rename shows on the tab and head at once', { skip: !browser }, async () => {
  try {
    const r = await page('/p/AYD/settings', { width: WIDE, until: 'Display title', actions: [typeInto('.sec input[type=text]', 'Alpha Yard Two'), clickText('.sec button', 'Save'), waitForText('Saved'), waitForText('Alpha Yard Two'), NAMES] });
    assert.deepEqual(r.results.at(-1).map((s) => s.trim()), ['Alpha Yard Two', 'Alpha Yard Two']);
    assert.equal(r.html.match(/class="sec"/g).length, 5);
  } finally { await rename('AYD', 'Alpha Yard'); }
});

test('a display title the server refuses shows its message and is not saved', { skip: !browser }, async () => {
  const tooLong = 'x'.repeat(DISPLAY_NAME_MAX + 1);
  const r = await page('/p/AYD/settings', { width: WIDE, until: 'Display title', actions: [typeInto('.sec input[type=text]', tooLong), clickText('.sec button', 'Save'), waitForText(`displayName must be ${DISPLAY_NAME_MAX} chars or fewer`)], measure: 'document.querySelector(".set").innerText' });
  assert.equal(r.results.at(-1), true, 'the server message shows');
  assert.doesNotMatch(r.measured, /Saved/);
});

test('the title field holds at most 48 characters and Save waits for a title', { skip: !browser }, async () => {
  const r = await page('/p/AYD/settings', { width: WIDE, until: 'Display title', actions: [typeInto('.sec input[type=text]', '   ')], measure: "({ max: document.querySelector('.sec input[type=text]').maxLength, saveDisabled: [...document.querySelectorAll('.sec button')].find((b) => b.textContent.trim() === 'Save').disabled })" });
  assert.deepEqual(r.measured, { max: DISPLAY_NAME_MAX, saveDisabled: true });
});

test('the pin switch pins and unpins the tab', { skip: !browser }, async () => {
  const r = await page('/p/BWK/settings', { width: WIDE, until: 'Display title', beforeLoad: NO_PINS, actions: [click('.sw'), PINS, SWITCH, click('.sw'), PINS, SWITCH] });
  assert.deepEqual([r.results[1], r.results[4]], [['BWK'], []]);
  assert.deepEqual([r.results[2], r.results[5]], [['Pinned', 'true', true], ['Not pinned', 'false', false]]);
});

test('the types and priorities cards list the project configuration; identity names the folder, not the code', { skip: !browser }, async () => {
  const r = await page('/p/AYD/settings', { width: WIDE, until: 'Display title', measure: "[...document.querySelectorAll('.set .sec')].map((s) => ({ h: s.querySelector('h2').textContent, chips: [...s.querySelectorAll('.chip')].map((c) => c.textContent.trim()) }))" });
  const [title, tab, types, priorities, identity] = r.measured;
  assert.deepEqual([title.h, tab.h, types.h, priorities.h, identity.h], ['Display title', 'Project tab', 'Ticket types', 'Priorities', 'Identity']);
  assert.deepEqual(types.chips, ['bug', 'feature']);
  assert.deepEqual(priorities.chips, ['critical', 'high', 'medium', 'low']);
  assert.deepEqual(identity.chips, ['alpha-yard']);
  noCodes(r.text, 'settings');
});

test('cards: 1, 2 and 3 columns at 390, 1000 and 1500; no project code on the page', { skip: !browser }, async () => {
  const views = await renderWidths(browser, url('/p/AYD/settings'), [NARROW, MIDDLE, WIDE], { until: 'Display title', measure: layoutProbe(['.set .sec']) });
  assert.deepEqual(views.map((v) => new Set(v.measured.boxes['.set .sec'].map((b) => Math.round(b.left))).size), [1, 2, 3]);
  for (const v of views) { assertNoOverflow(v.measured); noCodes(v.text, 'settings'); }
});

test('amber stays off the settings screen, the pin switch on and off, narrow and wide', { skip: !browser }, async () => {
  for (const width of [NARROW, WIDE]) {
    const r = await page('/p/BWK/settings', { width, until: 'Display title', beforeLoad: NO_PINS, actions: [amberOutside(AMBER_ALLOWED), click('.sw'), amberOutside(AMBER_ALLOWED)] });
    assert.deepEqual([r.results[0], r.results[2]], [[], []], `the settings screen at ${width}`);
  }
});

const HOME_RULES = `(() => {
  const rules = [...document.styleSheets].flatMap((s) => [...s.cssRules]).flatMap(function walk(r) { return r.selectorText === undefined && r.cssRules ? [...r.cssRules].flatMap(walk) : [r]; })
    .filter((r) => r.selectorText && /\\.hp\\b/.test(r.selectorText));
  return { count: rules.length, hoverFocus: rules.filter((r) => /:hover|:focus/.test(r.selectorText)).length, withAmber: rules.filter((r) => /--lamp|242, ?169|#f2a900/i.test(r.cssText)).map((r) => r.selectorText) };
})()`;
const QUESTION_KIND_IS_DIM = `(() => {
  const home = document.querySelector('.home');
  const colorOf = (cls) => { const s = document.createElement('span'); s.className = cls; home.append(s); const c = getComputedStyle(s).color; s.remove(); return c; };
  return colorOf('kind question') === colorOf('kind');
})()`;

test('Home: panels of 340px columns, as many as fit; each head opens its project tab', { skip: !browser }, async () => {
  const [narrow, wide] = await renderWidths(browser, url('/'), [NARROW, WIDE], { until: 'across', measure: layoutProbe(['.home .panel']) });
  assert.equal(new Set(narrow.measured.boxes['.home .panel'].map((b) => Math.round(b.left))).size, 1);
  assert.ok(new Set(wide.measured.boxes['.home .panel'].map((b) => Math.round(b.left))).size >= 2);
  for (const v of [narrow, wide]) { assertNoOverflow(v.measured); noCodes(v.text, 'home'); }
});

test('a panel head opens its project tab', { skip: !browser }, async () => {
  const r = await page('/', { width: WIDE, until: 'across', beforeLoad: NO_PINS, actions: [clickText('.home .panel h2 a', 'Alpha Yard'), waitForPath('/p/AYD'), 'location.pathname'] });
  assert.equal(r.results.at(-1), '/p/AYD');
  assert.match(r.html, /class="ptab[^"]*active/);
});

test('Home: the page head carries the summary and an All boards link; the project row names every panel', { skip: !browser }, async () => {
  const r = await page('/', { width: WIDE, until: 'across', actions: [clickText('.hp .hhead a', 'All boards'), waitForPath('/all')] });
  assert.equal(r.results.at(-1), true);
  const home = await page('/', { width: WIDE, until: 'across', measure: "({ names: [...document.querySelectorAll('.hp .jump a')].map((a) => a.textContent.trim()), summary: document.querySelector('.hp .hhead').innerText })" });
  assert.deepEqual(home.measured.names, ['Alpha Yard 1', 'Beta Works 1']);
  assert.match(home.measured.summary, /2 items across 2 projects/);
});

test('amber stays off Home, in the panels, on hover and focus, narrow and wide', { skip: !browser }, async () => {
  for (const width of [NARROW, WIDE]) {
    const r = await page('/', { width, until: 'across', actions: [amberOutside(['.top']), HOME_RULES, QUESTION_KIND_IS_DIM] });
    assert.deepEqual(r.results[0], [], `Home at ${width}`);
    assert.ok(r.results[1].count > 0 && r.results[1].hoverFocus > 0, `the scan reaches the Home rules, hover and focus included: ${JSON.stringify(r.results[1])}`);
    assert.deepEqual(r.results[1].withAmber, [], 'no Home rule names the lamp color');
    assert.equal(r.results[2], true, 'a question kind is as dim as the other kinds');
  }
});
