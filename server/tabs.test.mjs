// tabs.test.mjs — every view of the web UI, opened in a real headless browser against a filled test store, shows what the store
// holds and never a project's letter code (KIT-T1838, KIT-D186). The real entry point runs as its own process, as published.
// The store: three projects whose folder names differ from their codes, one with a broken ticket file, two with long names
// (they fill the tab bar), one pinned project that no longer exists, and one question. A tab that shows nothing, fewer items
// than the store holds, or a code fails. The project tab bar, its + Project list and the phone switcher are covered here.
// Run: node --test server/tabs.test.mjs

import { test, before, after } from 'node:test';
import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { findBrowser, renderPage, renderWidths } from './browser-dom.mjs';
import { assertInside, assertMinSize, assertNoOverflow, layoutProbe } from './layout-probe.mjs';
import { click, clickText, waitForPath, waitForText } from './page-actions.mjs';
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
  { folder: 'meridian-harbour-logistics-planning-office', key: 'LONGA', name: 'Meridian Harbour Logistics Planning Office', tickets: [] },
  { folder: 'northern-coastline-freight-consolidation-programme', key: 'LONGB', name: 'Northern Coastline Freight Consolidation Programme', tickets: [] },
];
const SIX_PINS = `localStorage.setItem('kit:pinned-project-tabs', '${JSON.stringify(PROJECTS.map((p) => p.key))}')`;
const NO_PINS = "localStorage.removeItem('kit:pinned-project-tabs')";
const LONGB_NAME = PROJECTS.find((p) => p.key === 'LONGB').name;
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

test('+ Project lists every project by its proper name, also the one with a broken ticket file', { skip: !browser }, async () => {
  const { text } = await page('/', { until: 'class="padd', actions: [click('.padd'), waitForText(LONGB_NAME)] });
  for (const { name } of PROJECTS) assert.match(text, new RegExp(name), `the list lacks ${name}: ${text.replace(/\s+/g, ' ').slice(0, 400)}`);
  noCodes(text, 'the project list');
});

const EXPAND_AYD = "localStorage.setItem('ck.all.collapsed.AYD', '0')";
test('All boards uses the shared card and lists every project with its open count', { skip: !browser }, async () => {
  const { text, html } = await page('/all', { until: 'class="kcard', beforeLoad: EXPAND_AYD });
  assert.match(text, /Alpha Yard\s+6 open/);
  assert.match(text, /Beta Works\s+3 open/);
  assert.match(text, /Gamma Lab\s+0 open/);
  assert.match(html, /class="kcard/); assert.doesNotMatch(html, /class="ticket-card/);
  assert.doesNotMatch(html, /class="mv"/, 'a card on All boards has no Move button');
  noCodes(text, 'All boards');
});

test('a project board shows the four lanes with the counts of its store', { skip: !browser }, async () => {
  const { text } = await page('/p/AYD/kanban', { until: 'Nothing closed in the last day' });
  assert.match(text, /To do\s*2[\s\S]*In progress\s*2[\s\S]*Waiting on you\s*2[\s\S]*Done\s*0/);
  noCodes(text, 'the project board');
});

test('a ticket shows its title and the project name', { skip: !browser }, async () => {
  const { text } = await page('/p/AYD/t/AYD-T001', { until: 'alpha ticket 1' });
  assert.match(text, /alpha ticket 1/);
  assert.match(text, /Alpha Yard/);
  noCodes(text, 'the ticket');
});

const TICKET_STYLE = "({ ground: getComputedStyle(document.body).backgroundColor, font: getComputedStyle(document.querySelector('.ticket-detail h1')).fontFamily })";
test('the ticket page sits on the new tokens and fits at 390 and 1500', { skip: !browser }, async () => {
  const views = await renderWidths(browser, url('/p/AYD/t/AYD-T001'), [390, 1500], { until: 'alpha ticket 1', measure: `({ ...${layoutProbe(['.ticket-detail button'])}, style: ${TICKET_STYLE} })` });
  for (const v of views) {
    assertNoOverflow(v.measured); assertInside(v.measured, '.ticket-detail button');
    assert.match(v.text, /Alpha Yard/); noCodes(v.text, 'the ticket');
    assert.equal(v.measured.style.ground, 'rgb(227, 232, 237)'); assert.match(v.measured.style.font, /Hanken Grotesk/);
  }
});

test('project settings, mentions and questions open with data', { skip: !browser }, async () => {
  const settings = await page('/p/AYD/settings', { until: 'Display title', measure: "document.querySelector('.phead h1').textContent" });
  assert.equal(settings.measured.trim(), 'Alpha Yard');
  assert.match(settings.text, /Ticket types[\s\S]*Priorities[\s\S]*Identity/);
  noCodes(settings.text, 'settings');
  const mentions = await page('/mentions', { until: 'Mentions' });
  assert.match(mentions.text, /No @mentions|unread of/);
  const questions = await page('/questions', { until: 'Where is the yard gate?' });
  assert.match(questions.text, /Alpha Yard/);
  assert.match(questions.text, /Behind the shed/);
  noCodes(questions.text, 'the questions page');
});

test('pins: pinned tabs come back by name, a gone project says so, no pin shows no tab', { skip: !browser }, async () => {
  const pinned = await page('/', { until: 'Project not found', beforeLoad: `localStorage.setItem('kit:pinned-project-tabs', '${PINS}')` });
  assert.deepEqual([...pinned.html.matchAll(/<span class="nm">([^<]*)</g)].map((m) => m[1]), ['Alpha Yard', 'Project not found']);
  const none = await page('/', { until: 'class="padd', beforeLoad: NO_PINS });
  assert.doesNotMatch(none.html, /class="ptab/);
});

test('close: the active tab hands over to its neighbor; the last one goes Home; a pinned one returns after refresh', { skip: !browser }, async () => {
  const r = await page('/p/AYD', { until: 'ptab active', beforeLoad: NO_PINS, actions: [click('.padd'), waitForText('Beta Works'), clickText('.picker .it .nm', 'Beta Works'), waitForPath('/p/BWK'), click('.ptab.active .cx'), waitForPath('/p/AYD'), click('.ptab.active .cx'), waitForPath('/')] });
  assert.deepEqual([r.results[3], r.results[5], r.results[7]], [true, true, true]);
  const back = await page('/p/AYD', { until: 'ptab active', beforeLoad: `localStorage.setItem('kit:pinned-project-tabs','["AYD"]')`, actions: [click('.ptab.active .cx')] });
  assert.doesNotMatch(back.html, /class="ptab/);
  const refreshed = await page('/', { until: '<span class="nm">Alpha Yard<', beforeLoad: `localStorage.setItem('kit:pinned-project-tabs','["AYD"]')` });
  assert.match(refreshed.html, /<span class="nm">Alpha Yard</);
});

test('pin: the pin mark on a tab keeps it across a refresh, and a second press lets it go', { skip: !browser }, async () => {
  const STORED = "localStorage.getItem('kit:pinned-project-tabs')";
  const r = await page('/p/AYD', { until: 'ptab active', beforeLoad: NO_PINS, actions: [click('.ptab.active .px'), STORED, click('.ptab.active .px'), STORED] });
  assert.deepEqual([r.results[1], r.results[3]], ['["AYD"]', '[]']);
});

const PIN_STATE = (selector) => `(() => { const b = document.querySelector(${JSON.stringify(selector)}); return [b.getAttribute('aria-label'), b.getAttribute('aria-pressed')]; })()`;
test('the pin button keeps one label and shows its state with aria-pressed, on the tab and in the phone sheet', { skip: !browser }, async () => {
  const tab = await page('/p/AYD', { width: 1500, until: 'ptab active', beforeLoad: NO_PINS, actions: [PIN_STATE('.ptab.active .px'), click('.ptab.active .px'), PIN_STATE('.ptab.active .px')] });
  assert.deepEqual(tab.results[0], ['Pin Alpha Yard', 'false']);
  assert.deepEqual(tab.results[2], ['Pin Alpha Yard', 'true']);
  const sheet = await page('/p/AYD', { width: 390, until: 'class="pswitch', beforeLoad: NO_PINS, actions: [click('.pswitch .cur'), waitForText('Add a project'), PIN_STATE('.srow.active .px'), click('.srow.active .px'), PIN_STATE('.srow.active .px')] });
  assert.deepEqual(sheet.results[2], ['Pin Alpha Yard', 'false']);
  assert.deepEqual(sheet.results[4], ['Pin Alpha Yard', 'true']);
});

test('a project tab names its project, never its code, at 1500 wide; the picker row opens the project', { skip: !browser }, async () => {
  const r = await page('/', { width: 1500, until: 'class="padd', beforeLoad: NO_PINS, actions: [click('.padd'), waitForText('Gamma Lab'), clickText('.picker .it .nm', 'Gamma Lab'), waitForText('Gamma Lab')], measure: 'location.pathname' });
  assert.equal(r.measured, '/p/GLB');
  assert.match(r.html, /<span class="nm">Gamma Lab</);
  assert.doesNotMatch(r.html, /class="picker/, 'the list closes once a project is chosen');
});

test('the active tab and + Project stay visible at 390 and 1500', { skip: !browser }, async () => {
  const views = await renderWidths(browser, url('/p/AYD'), [390, 1500], { until: 'ptab active', beforeLoad: NO_PINS, actions: [waitForText('Alpha Yard')], measure: layoutProbe(['.ptab.active', '.padd', '.pswitch .cur']) });
  const [phone, desk] = views.map((v) => v.measured);
  assertNoOverflow(phone); assertNoOverflow(desk);
  assertInside(phone, '.pswitch .cur');
  assert.equal(phone.boxes['.ptab.active'].length, 0, 'the tab strip gives way to the switcher on a phone');
  assertInside(desk, '.ptab.active'); assertInside(desk, '.padd');
  assert.equal(desk.boxes['.pswitch .cur'].length, 0);
});

test('the active tab stays clear of + Project at 760 wide with six tabs open', { skip: !browser }, async () => {
  const [v] = await renderWidths(browser, url('/p/LONGB'), [760], { until: 'ptab active', beforeLoad: SIX_PINS, actions: [waitForText(LONGB_NAME)], measure: layoutProbe(['.ptab.active', '.padd']) });
  assert.ok(v.measured.boxes['.ptab.active'][0].right <= v.measured.boxes['.padd'][0].left, 'the active tab runs under + Project');
  assertInside(v.measured, '.padd');
});

const BAR_END = `(() => {
  const rect = (e) => { const r = e.getBoundingClientRect(); return { left: r.left, right: r.right }; };
  const bar = document.querySelector('.pbar');
  const active = rect(bar.querySelector('.ptab.active'));
  const addBefore = rect(bar.querySelector('.padd'));
  bar.scrollLeft = bar.scrollWidth;
  const tabs = [...bar.querySelectorAll('.ptab')];
  return { bar: rect(bar), count: tabs.length, active, addBefore, last: rect(tabs.at(-1)), add: rect(bar.querySelector('.padd')) };
})()`;
test('closing the last tab at 760 leaves no blank run at the end of the bar', { skip: !browser }, async () => {
  const r = await page('/p/LONGB', { width: 760, until: 'ptab active', beforeLoad: SIX_PINS, actions: [waitForText(LONGB_NAME), click('.ptab:last-of-type .cx'), waitForPath('/p/LONGA'), BAR_END] });
  const m = r.results.at(-1);
  assert.equal(m.count, PROJECTS.length - 1, 'the last tab closed');
  assert.ok(m.active.left >= m.bar.left && m.active.right <= m.addBefore.left, `the active tab ${m.active.left}..${m.active.right} is not clear of + Project at ${m.addBefore.left}`);
  assert.ok(m.last.right > m.bar.left && m.last.right <= m.bar.right, `the last tab ends at ${m.last.right}, outside the bar ${m.bar.left}..${m.bar.right}`);
  assert.ok(m.add.left - m.last.right <= 12, `${m.add.left - m.last.right}px of blank bar between the last tab and + Project`);
});

test('phone: one switcher button, a sheet with 44px pin and close, nothing wider than the screen', { skip: !browser }, async () => {
  const [v] = await renderWidths(browser, url('/p/AYD'), [390], { until: 'class="pswitch', beforeLoad: NO_PINS, actions: [click('.pswitch .cur'), waitForText('Add a project')], measure: layoutProbe(['.pbar', '.pswitch .cur', '.srow .px', '.srow .cx']) });
  assert.equal(v.measured.boxes['.pbar'].length, 0);
  assertMinSize(v.measured, '.srow .px', 44); assertMinSize(v.measured, '.srow .cx', 44);
  assertNoOverflow(v.measured); assert.match(v.text, /Alpha Yard/); noCodes(v.text, 'the switcher');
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

test('the project head shows the name, five page tabs with counts, New ticket, and no project code', { skip: !browser }, async () => {
  const { text, html } = await page('/p/AYD', { until: 'class="phead' });
  assert.match(text, /Alpha Yard/);
  for (const t of ['Overview', 'Kanban', 'Questions', 'Mentions', 'Settings']) assert.match(text, new RegExp(t));
  assert.match(text, /Kanban\s*6/);
  assert.doesNotMatch(html, /class="key"/);
  noCodes(text, 'the project head');
});
test('every page tab is inside the screen at 390; nothing overflows at 390 or 1500', { skip: !browser }, async () => {
  const views = await renderWidths(browser, url('/p/AYD'), [390, 1500], { until: 'class="phead', actions: [waitForText('Alpha Yard')], measure: layoutProbe(['.ptabs a', '.phead .acts .btn']) });
  for (const v of views) { assertNoOverflow(v.measured); assertInside(v.measured, '.ptabs a'); assertInside(v.measured, '.phead .acts .btn'); }
});
test('a gone project says so in tab and head', { skip: !browser }, async () => {
  const { text } = await page('/p/GONE', { until: 'Project not found' });
  assert.match(text, /Project not found/); noCodes(text, 'a gone project');
  const head = await page('/p/GONE', { until: 'class="phead', measure: "document.querySelector('.phead h1').textContent" });
  assert.equal(head.measured, 'Project not found');
});
const GO_MALFORMED = "history.pushState({}, '', '/p/%E0%A4%A'); dispatchEvent(new PopStateEvent('popstate'))";
test('a malformed percent escape in the address leaves the app standing and says the project is not found', { skip: !browser }, async () => {
  const r = await page('/', { until: 'class="top"', actions: [GO_MALFORMED, waitForText('Project not found')] });
  assert.equal(r.results[1], true, `the page reads: ${r.text.slice(0, 200)}`);
  assert.match(r.text, /Waiting/);
});
test('page tabs are addresses: /p/AYD/kanban marks Kanban; /p/AYD/settings still opens settings', { skip: !browser }, async () => {
  const CURRENT = "document.querySelector('.ptabs a[aria-current=\"page\"]').textContent";
  assert.match((await page('/p/AYD/kanban', { until: 'class="phead', measure: CURRENT })).measured, /^Kanban/);
  const s = await page('/p/AYD/settings', { until: 'Display title', measure: CURRENT });
  assert.match(s.measured, /^Settings/); assert.match(s.text, /Display title/);
});
test('a ticket opens inside the project head with no page tab marked', { skip: !browser }, async () => {
  const r = await page('/p/AYD/t/AYD-T001', { until: 'alpha ticket 1', measure: "[document.querySelectorAll('.phead').length, document.querySelectorAll('.ptabs a[aria-current]').length]" });
  assert.deepEqual(r.measured, [1, 0]);
});
