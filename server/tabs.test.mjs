// tabs.test.mjs — every view of the web UI, opened in a real headless browser against a filled test store, shows what the store
// holds and never a project's letter code (KIT-T1838, KIT-D186). The real entry point runs as its own process, as published.
// The store: three projects whose folder names differ from their codes (a fourth has a broken ticket file), one pinned project
// that no longer exists, and one question. A tab that shows nothing, fewer items than the store holds, or a code fails.
// Run: node --test server/tabs.test.mjs

import { test, before, after } from 'node:test';
import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { findBrowser, renderPage, renderWidths } from './browser-dom.mjs';
import { assertInside, assertNoOverflow, layoutProbe } from './layout-probe.mjs';
import { click, clickText } from './page-actions.mjs';
import { startServer } from './test-server.mjs';
import { writeUiStore } from './ui-fixture.mjs';

const base = mkdtempSync(join(tmpdir(), 'kit-tabs-'));
const home = join(base, 'home');
mkdirSync(home, { recursive: true });
process.env.CLAUDE_HOME = home;
const { addQuestion, answerQuestion } = await import('../hooks/lib/asked-store.mjs');

const PAGE_LIMIT_MS = 40000;
const PINS = JSON.stringify(['AYD', 'GONE']);
const tickets = (...statuses) => statuses.map((status) => ({ status }));
const PROJECTS = [
  { folder: 'alpha-yard', key: 'AYD', name: 'Alpha Yard', tickets: tickets('todo', 'todo', 'doing', 'doing', 'review', 'review', 'done') },
  { folder: 'beta-works', key: 'BWK', name: 'Beta Works', tickets: tickets('todo', 'doing', 'review') },
  { folder: 'gamma-lab', key: 'GLB', name: 'Gamma Lab', tickets: [] },
  { folder: 'bad-store', key: 'BAD', name: 'Bad Store', tickets: [], broken: true },
];
const WAITING = PROJECTS.flatMap((p) => p.tickets).filter((t) => t.status === 'review').length;
const TICKET_ID = /\b[A-Z]{2,5}-[TDQN]\d+\b/g;

let server;
const url = (path) => server.url(path);
const noIds = (text) => text.replace(TICKET_ID, '');

before(async () => {
  const asked = addQuestion(join(home, 'claude-kit-asked'), { project: 'alpha-yard', session: 's', words: 'Where is the yard gate?', message: 'Where is the yard gate?' });
  answerQuestion(join(home, 'claude-kit-asked'), asked.id, { text: 'Behind the shed.' });
  server = await startServer({ base, registry: writeUiStore(base, PROJECTS) });
});
after(async () => {
  await server.stop();
  try { rmSync(base, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 }); } catch { /* the server's files may still be closing */ }
});

const browser = findBrowser();
const page = (path, opts) => renderPage(browser, url(path), { limitMs: PAGE_LIMIT_MS, ...opts });
const noCodes = (text, label) => {
  const stripped = noIds(text);
  for (const { key } of PROJECTS) assert.doesNotMatch(stripped, new RegExp(`\\b${key}\\b`), `${label} shows the code ${key} outside a ticket id`);
};

test('the start page lists the waiting items of the store, under proper project names', { skip: !browser }, async () => {
  const { text } = await page('/', { until: 'across 2 projects' });
  assert.match(text, /3 items across 2 projects/);
  assert.match(text, /Alpha Yard/);
  assert.match(text, /Beta Works/);
  assert.match(text, /1 question still|1 answer not yet seen|1 answers? not yet seen/i);
  noCodes(text, 'the start page');
});

test('the project dropdown lists every project by its proper name, also the one with a broken ticket file', { skip: !browser }, async () => {
  const { text } = await page('/', { until: 'across 2 projects', actions: [click('.secondary-nav .dropdown-trigger')] });
  for (const { name } of PROJECTS) assert.match(text, new RegExp(name), `the dropdown lacks ${name}: ${text.replace(/\s+/g, ' ').slice(0, 400)}`);
  noCodes(text, 'the dropdown');
});

test('All boards: every project with its open count', { skip: !browser }, async () => {
  const { text } = await page('/all', { until: '6 open' });
  assert.match(text, /Alpha Yard\s+6 open/);
  assert.match(text, /Beta Works\s+3 open/);
  assert.match(text, /Gamma Lab\s+0 open/);
  noCodes(text, 'All boards');
});

test('a project board holds every ticket of its store', { skip: !browser }, async () => {
  const { text } = await page('/p/AYD', { until: '7 tickets' });
  assert.match(text, /Alpha Yard board/);
  assert.match(text, /7 tickets/);
  noCodes(text, 'the project board');
});

test('a ticket shows its title and the project name', { skip: !browser }, async () => {
  const { text } = await page('/p/AYD/t/AYD-T001', { until: 'alpha ticket 1' });
  assert.match(text, /alpha ticket 1/);
  assert.match(text, /Alpha Yard/);
  noCodes(text, 'the ticket');
});

test('project settings, mentions and questions open with data', { skip: !browser }, async () => {
  const settings = await page('/p/AYD/settings', { until: 'Display title' });
  assert.match(settings.text, /Alpha Yard settings/);
  noCodes(settings.text, 'settings');
  const mentions = await page('/mentions', { until: 'Mentions' });
  assert.match(mentions.text, /No @mentions|unread of/);
  const questions = await page('/questions', { until: 'Where is the yard gate?' });
  assert.match(questions.text, /Alpha Yard/);
  assert.match(questions.text, /Behind the shed/);
  noCodes(questions.text, 'the questions page');
});

test('pins: a pinned project keeps its tab under its name, a pinned project that is gone says so, and with no pin no project tab shows', { skip: !browser }, async () => {
  const pinned = await page('/', { until: 'across 2 projects', beforeLoad: `localStorage.setItem('kit:pinned-project-tabs', '${PINS}')` });
  const tabs = [...pinned.html.matchAll(/<span class="tab-label">([^<]*)</g)].map((m) => m[1]);
  assert.deepEqual(tabs, ['Alpha Yard', 'Project not found'], `the pinned tabs, from ${pinned.html.slice(pinned.html.indexOf('tabbar'), pinned.html.indexOf('tabbar') + 700)}`);
  const none = await page('/', { until: 'across 2 projects', beforeLoad: "localStorage.removeItem('kit:pinned-project-tabs')" });
  assert.doesNotMatch(none.html, /tab--project/);
});

const THEME = 'document.documentElement.dataset.theme';
test('System is the default and follows the OS scheme live', { skip: !browser }, async () => {
  const r = await page('/', { until: 'class="top"', colorScheme: 'light', actions: [THEME, { colorScheme: 'dark' }, THEME] });
  assert.deepEqual([r.results[0], r.results[2]], ['light', 'dark']);
});
test('a stored choice beats the OS', { skip: !browser }, async () => {
  const dark = await page('/', { until: 'class="top"', colorScheme: 'light', beforeLoad: "localStorage.setItem('kit:theme','dark')", measure: 'getComputedStyle(document.body).backgroundColor' });
  assert.equal(dark.measured, 'rgb(8, 15, 22)');
  const light = await page('/', { until: 'class="top"', colorScheme: 'dark', beforeLoad: "localStorage.setItem('kit:theme','light')", measure: THEME });
  assert.equal(light.measured, 'light');
});

// Records data-theme at the moment the parser inserts #root: only an inline script in the head can have set it by then,
// because the module bundle runs after parsing ends.
const THEME_AT_ROOT = `window.__themeAtRoot = undefined; new MutationObserver((_, watch) => { if (document.getElementById('root')) { window.__themeAtRoot = document.documentElement.dataset.theme ?? null; watch.disconnect(); } }).observe(document, { childList: true, subtree: true });`;
test('the theme is set before the page body is parsed, so the first paint has the right ground', { skip: !browser }, async () => {
  const seen = async (colorScheme, stored) => (await page('/', { until: 'class="top"', colorScheme, beforeLoad: `${stored ? `localStorage.setItem('kit:theme','${stored}');` : ''}${THEME_AT_ROOT}`, measure: 'window.__themeAtRoot' })).measured;
  assert.equal(await seen('light', 'dark'), 'dark');
  assert.equal(await seen('dark', 'light'), 'light');
  assert.equal(await seen('dark', null), 'dark');
  assert.equal(await seen('light', null), 'light');
});
test('the user menu sets the theme and remembers it', { skip: !browser }, async () => {
  const r = await page('/', { until: 'class="top"', actions: [click('.me'), clickText('[role="menu"] label', 'Dark'), "localStorage.getItem('kit:theme')", THEME] });
  assert.deepEqual(r.results.slice(-2), ['dark', 'dark']);
});
test('the user menu names who is signed in and offers Light, Dark and System', { skip: !browser }, async () => {
  const r = await page('/', { until: 'class="top"', actions: [click('.me')], measure: "document.querySelector('[role=\"menu\"]').innerText" });
  assert.match(r.measured, /Signed in as/);
  for (const choice of ['Light', 'Dark', 'System']) assert.match(r.measured, new RegExp(choice));
});
test('the top bar shows Waiting, Questions and Mentions with counts, and fits at 390 and 1500', { skip: !browser }, async () => {
  const badgeShown = `new Promise((resolve) => { const end = Date.now() + 8000; const look = () => (document.querySelector('.top a .badge') || Date.now() > end ? resolve(true) : setTimeout(look, 50)); look(); })`;
  const views = await renderWidths(browser, url('/'), [390, 1500], { until: 'class="top"', actions: [badgeShown], measure: layoutProbe(['.top a', '.top .me']) });
  for (const v of views) { assertNoOverflow(v.measured); assertInside(v.measured, '.top a'); assertInside(v.measured, '.top .me'); }
  const labels = views[1].measured.boxes['.top a'].map((b) => b.text);
  assert.ok(labels.some((t) => new RegExp(`^Waiting\\s*${WAITING}$`).test(t)), `the top bar links read ${JSON.stringify(labels)}`);
  assert.ok(labels.some((t) => t.startsWith('Questions')) && labels.some((t) => t.startsWith('Mentions')), `the top bar links read ${JSON.stringify(labels)}`);
});
