// ui-kanban.test.mjs — the project Kanban, opened in a real headless browser against a filled test store: the four lanes and their
// counts, Done holding the last day's closes, drag and the Move menu, the reason dialog, a refused move snapping back, and the
// filters. KAN holds two to do, two in progress (one a bug, one with landed commits), one waiting, and two closed tickets (1 h and
// 30 h ago); SGN needs a sign-off record before a ticket can wait; EMD holds nothing.
// Run: node --test server/ui-kanban.test.mjs

import { test, before, after } from 'node:test';
import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { findBrowser, renderPage, renderWidths } from './browser-dom.mjs';
import { AMBER_ALLOWED, amberOutside, assertInside, assertNoOverflow, layoutProbe } from './layout-probe.mjs';
import { click, clickText, dragTo, typeInto, waitForText } from './page-actions.mjs';
import { startServer } from './test-server.mjs';
import { stampAgo, writeUiStore } from './ui-fixture.mjs';

const base = mkdtempSync(join(tmpdir(), 'kit-kanban-'));
const home = join(base, 'home');
mkdirSync(home, { recursive: true });
process.env.CLAUDE_HOME = home;
delete process.env.KIT_USER;

const PAGE_LIMIT_MS = 40000;
const HOUR_MS = 3600e3;
const closedLine = (hoursAgo) => `- [${stampAgo(hoursAgo * HOUR_MS)}] (status) review → done`;
const PROJECTS = [
  {
    folder: 'kanban-yard', key: 'KAN', displayName: 'Kanban Yard', uat: 'none',
    tickets: [
      { status: 'todo', priority: 'high' }, { status: 'todo', priority: 'critical' },
      { status: 'doing', type: 'bug', priority: 'medium' }, { status: 'doing', landed: true }, { status: 'review' },
      { status: 'done', archived: true, history: [closedLine(1)] }, { status: 'done', archived: true, history: [closedLine(30)] },
    ],
  },
  { folder: 'signoff-works', key: 'SGN', displayName: 'Signoff Works', uat: 'required', tickets: [{ status: 'doing' }] },
  { folder: 'empty-depot', key: 'EMD', displayName: 'Empty Depot', tickets: [] },
];
const TICKET_ID = /\b[A-Z]{2,5}-[TDQN]\d+\b/g;

let server;
const url = (path) => server.url(path);

before(async () => { server = await startServer({ base, registry: writeUiStore(base, PROJECTS) }); });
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
const statusOf = async (key, id) => (await (await fetch(url(`/api/projects/${key}/tickets`))).json()).data.find((t) => t.id === id).status;
const restore = async (key, id, status) => {
  const response = await fetch(url(`/api/projects/${key}/tickets/${id}/status`), {
    method: 'POST', headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ status, agent: 'tester', comment: { text: 'putting the fixture back' } }),
  });
  assert.ok(response.ok, `restoring ${id} to ${status} answered ${response.status}: ${await response.text()}`);
};

test('1500: four lanes with counts, cards by priority then id, Done holds only the last day with its age', { skip: !browser }, async () => {
  const { text, measured } = await page('/p/KAN/kanban', { width: 1500, until: 'Waiting on you', measure: layoutProbe(['.kcol[data-st="todo"] .kcard .tid']) });
  assert.match(text, /To do\s*2[\s\S]*In progress\s*2[\s\S]*Waiting on you\s*1[\s\S]*Done\s*1/);
  assert.deepEqual(measured.boxes['.kcol[data-st="todo"] .kcard .tid'].map((b) => b.text), ['KAN-T002', 'KAN-T001']);
  assert.match(text, /closed 1h ago/); assert.doesNotMatch(text, /KAN-T007/); noCodes(text, 'the board');
});
test('an empty Done lane says so', { skip: !browser }, async () => assert.match((await page('/p/EMD/kanban?lane=done', { width: 390, until: 'Done' })).text, /Nothing closed in the last day/));
test('390: four lane buttons fill the width, each at least 44px tall and inside the screen; one lane shows', { skip: !browser }, async () => {
  const [v] = await renderWidths(browser, url('/p/KAN/kanban'), [390], { until: 'Waiting on you', measure: layoutProbe(['.lanes button', '.kb .panel']) });
  assert.equal(v.measured.boxes['.lanes button'].length, 4);
  assertInside(v.measured, '.lanes button'); assert.ok(v.measured.boxes['.lanes button'].every((b) => b.height >= 44));
  assert.equal(v.measured.boxes['.kb .panel'].length, 1); assertNoOverflow(v.measured);
});
test('the narrow lane is held in the address and defaults to Waiting on you', { skip: !browser }, async () => {
  const SHOWN = "document.querySelector('.kb .panel.show').dataset.st";
  assert.equal((await page('/p/KAN/kanban', { width: 390, until: 'Waiting on you', measure: SHOWN })).measured, 'review');
  assert.equal((await page('/p/KAN/kanban?lane=doing', { width: 390, until: 'KAN-T003', measure: SHOWN })).measured, 'doing');
  const tapped = await page('/p/KAN/kanban', { width: 390, until: 'Waiting on you', actions: [clickText('.lanes button', 'To do2'), 'location.search'] });
  assert.equal(tapped.results.at(-1), '?lane=todo');
});
test('1500: four lanes side by side, nothing overflows', { skip: !browser }, async () => {
  const [v] = await renderWidths(browser, url('/p/KAN/kanban'), [1500], { until: 'Waiting on you', measure: layoutProbe(['.kcol']) });
  assert.equal(v.measured.boxes['.kcol'].length, 4); assertNoOverflow(v.measured);
  assert.equal(new Set(v.measured.boxes['.kcol'].map((b) => Math.round(b.top))).size, 1);
  assert.ok(v.measured.boxes['.kcol'].every((b) => b.bottom <= v.measured.viewportHeight));
});
test('every card outside Done is draggable and shows a Move button, at 390 and 1500', { skip: !browser }, async () => {
  const COUNTS = "({ drag: document.querySelectorAll('.kcol:not([data-st=\"done\"]) .kcard[draggable=\"true\"]').length, mv: document.querySelectorAll('.kcol:not([data-st=\"done\"]) .kcard .mv').length, all: document.querySelectorAll('.kcol:not([data-st=\"done\"]) .kcard').length })";
  for (const width of [390, 1500]) {
    const { measured } = await page('/p/KAN/kanban', { width, until: 'KAN-T001', measure: COUNTS });
    assert.equal(measured.drag, measured.all); assert.equal(measured.mv, measured.all); assert.ok(measured.all > 0);
  }
});
test('a forward drag writes at once and toasts', { skip: !browser }, async () => {
  try {
    const r = await page('/p/KAN/kanban', { width: 1500, until: 'KAN-T001', actions: [dragTo('[data-id="KAN-T001"]', '.kcol[data-st="doing"]'), waitForText('KAN-T001 moved to In progress')] });
    assert.deepEqual(r.results.slice(-1), [true]);
    assert.equal(await statusOf('KAN', 'KAN-T001'), 'doing');
  } finally { await restore('KAN', 'KAN-T001', 'todo'); }
});
test('a backward drag asks why; Cancel puts it back and writes nothing; a reason moves it', { skip: !browser }, async () => {
  const cancel = await page('/p/KAN/kanban', { width: 1500, until: 'KAN-T005', actions: [dragTo('[data-id="KAN-T005"]', '.kcol[data-st="doing"]'), waitForText('What needs to change'), clickText('.reason button', 'Cancel'), "document.querySelector('[data-id=\"KAN-T005\"]').closest('.kcol').dataset.st"] });
  assert.equal(cancel.results.at(-1), 'review'); assert.equal(await statusOf('KAN', 'KAN-T005'), 'review');
  try {
    await page('/p/KAN/kanban', { width: 1500, until: 'KAN-T005', actions: [dragTo('[data-id="KAN-T005"]', '.kcol[data-st="doing"]'), typeInto('.reason textarea', 'tighten the copy'), clickText('.reason button', 'Move'), waitForText('KAN-T005 moved to In progress')] });
    assert.equal(await statusOf('KAN', 'KAN-T005'), 'doing');
    assert.match(JSON.stringify((await (await fetch(url('/api/projects/KAN/tickets/KAN-T005'))).json()).data.comments), /tighten the copy/);
  } finally { await restore('KAN', 'KAN-T005', 'review'); }
});
test('the reason dialog is titled for the card, labels its box, and keeps Move off until a reason is typed', { skip: !browser }, async () => {
  const MOVE_DISABLED = "[...document.querySelectorAll('.reason button')].find((b) => b.textContent.trim() === 'Move').disabled";
  const r = await page('/p/KAN/kanban', { width: 1500, until: 'KAN-T005', actions: [dragTo('[data-id="KAN-T005"]', '.kcol[data-st="doing"]'), waitForText('Send KAN-T005 back to In progress?'), MOVE_DISABLED, typeInto('.reason textarea', 'a reason'), MOVE_DISABLED] });
  assert.equal(r.results[1], true); assert.equal(r.results[2], true); assert.equal(r.results[4], false);
  assert.match(r.text, /What needs to change/);
  assert.equal(await statusOf('KAN', 'KAN-T005'), 'review');
});
test('Done takes no drops and its cards do not drag or offer Move', { skip: !browser }, async () => {
  const r = await page('/p/KAN/kanban', { width: 1500, until: 'KAN-T003', actions: [dragTo('[data-id="KAN-T003"]', '.kcol[data-st="done"]'), 'new Promise((r) => setTimeout(r, 1500))'], measure: "({ drag: document.querySelector('[data-id=\"KAN-T006\"]').getAttribute('draggable'), mv: !!document.querySelector('[data-id=\"KAN-T006\"] .mv') })" });
  assert.equal(await statusOf('KAN', 'KAN-T003'), 'doing'); assert.notEqual(r.measured.drag, 'true'); assert.equal(r.measured.mv, false);
});
test('a refused move snaps back and shows the server\'s message', { skip: !browser }, async () => {
  const sgn = await page('/p/SGN/kanban', { width: 1500, until: 'SGN-T001', actions: [dragTo('[data-id="SGN-T001"]', '.kcol[data-st="review"]'), waitForText('evidence floor: cannot move')] });
  assert.deepEqual(sgn.results.slice(-1), [true]); assert.equal(await statusOf('SGN', 'SGN-T001'), 'doing');
  const landed = await page('/p/KAN/kanban', { width: 1500, until: 'KAN-T004', actions: [dragTo('[data-id="KAN-T004"]', '.kcol[data-st="todo"]'), typeInto('.reason textarea', 'redo it'), clickText('.reason button', 'Move'), waitForText('landed commit(s) are recorded')] });
  assert.deepEqual(landed.results.slice(-1), [true]); assert.equal(await statusOf('KAN', 'KAN-T004'), 'doing');
});
test('a refused card is back in its own lane on screen under the server\'s message', { skip: !browser }, async () => {
  const LANE_OF = "document.querySelector('[data-id=\"SGN-T001\"]').closest('.kcol').dataset.st";
  const TOAST = "document.querySelector('.toast') ? document.querySelector('.toast').textContent : ''";
  const r = await page('/p/SGN/kanban', { width: 1500, until: 'SGN-T001', actions: [dragTo('[data-id="SGN-T001"]', '.kcol[data-st="review"]'), waitForText('evidence floor: cannot move'), LANE_OF, TOAST] });
  assert.equal(r.results[2], 'doing'); assert.match(r.results[3], /evidence floor: cannot move/);
});
// Counts, from the page's first script on, the board list requests issued (`loads`) and finished (`done`) and the
// project-changed announcements (`announced`).
const WATCH_LOADS = `(() => {
  const watch = { loads: 0, done: 0, announced: 0 };
  window.__watch = watch;
  const realFetch = window.fetch.bind(window);
  window.fetch = (input, init) => {
    const target = typeof input === 'string' ? input : input.url;
    if (!/\\/tickets\\?closedWithinHours=24/.test(target)) return realFetch(input, init);
    watch.loads += 1;
    return realFetch(input, init).finally(() => { watch.done += 1; });
  };
  window.addEventListener('kit:projects-changed', () => { watch.announced += 1; });
})()`;
// Resolves with the counts once `loads` requests were issued and all have finished, then after ten more animation frames, so a
// second reload that follows the first is counted. A bounded wait; { timedOut: true } when the requests never settle.
const loadsSettled = (loads) => `new Promise((resolve) => {
  const end = Date.now() + 8000;
  const afterFrames = (n, then) => (n === 0 ? then() : requestAnimationFrame(() => afterFrames(n - 1, then)));
  const check = () => {
    const w = window.__watch;
    if (w.loads >= ${loads} && w.done === w.loads) afterFrames(10, () => resolve({ loads: w.loads, done: w.done, announced: w.announced }));
    else if (Date.now() >= end) resolve({ loads: w.loads, done: w.done, announced: w.announced, timedOut: true });
    else setTimeout(check, 50);
  };
  check();
})`;
test('a successful move announces once and reloads the board once', { skip: !browser }, async () => {
  try {
    const r = await page('/p/KAN/kanban', { width: 1500, until: 'KAN-T001', beforeLoad: WATCH_LOADS, actions: [dragTo('[data-id="KAN-T001"]', '.kcol[data-st="doing"]'), waitForText('KAN-T001 moved to In progress'), loadsSettled(2)] });
    assert.deepEqual(r.results.at(-1), { loads: 2, done: 2, announced: 1 });
  } finally { await restore('KAN', 'KAN-T001', 'todo'); }
});
test('a refused move reloads the board once and announces nothing', { skip: !browser }, async () => {
  const r = await page('/p/SGN/kanban', { width: 1500, until: 'SGN-T001', beforeLoad: WATCH_LOADS, actions: [dragTo('[data-id="SGN-T001"]', '.kcol[data-st="review"]'), waitForText('evidence floor: cannot move'), loadsSettled(2)] });
  assert.deepEqual(r.results.at(-1), { loads: 2, done: 2, announced: 0 });
});
test('the Move menu moves a card to another lane and never offers Done', { skip: !browser }, async () => {
  try {
    const r = await page('/p/KAN/kanban?lane=todo', { width: 390, until: 'KAN-T002', actions: [click('[data-id="KAN-T002"] .mv'), "[...document.querySelectorAll('[data-id=\"KAN-T002\"] .mvmenu button')].map((b) => b.textContent)", clickText('[data-id="KAN-T002"] .mvmenu button', 'In progress'), waitForText('KAN-T002 moved to In progress')] });
    assert.deepEqual(r.results[1], ['In progress', 'Waiting on you']); assert.equal(r.results.at(-1), true);
    assert.equal(await statusOf('KAN', 'KAN-T002'), 'doing');
  } finally { await restore('KAN', 'KAN-T002', 'todo'); }
});
test('narrow: dropping a card on a lane button moves it', { skip: !browser }, async () => {
  try {
    const r = await page('/p/KAN/kanban?lane=todo', { width: 390, until: 'KAN-T001', actions: [dragTo('[data-id="KAN-T001"]', '.lanes button[data-st="review"]'), waitForText('KAN-T001 moved to Waiting on you')] });
    assert.deepEqual(r.results.slice(-1), [true]); assert.equal(await statusOf('KAN', 'KAN-T001'), 'review');
  } finally { await restore('KAN', 'KAN-T001', 'todo'); }
});
test('the type filter and the find box narrow every lane and its count', { skip: !browser }, async () => {
  const CARDS = "[...document.querySelectorAll('.kcard .tid')].map((e) => e.textContent).sort()";
  const bug = await page('/p/KAN/kanban', { width: 1500, until: 'KAN-T001', actions: [clickText('.tool .seg button', 'Bug'), CARDS] });
  assert.deepEqual(bug.results.at(-1), ['KAN-T003']); assert.match(bug.text, /To do\s*0[\s\S]*In progress\s*1[\s\S]*Waiting on you\s*0[\s\S]*Done\s*0/);
  const find = await page('/p/KAN/kanban', { width: 1500, until: 'KAN-T001', actions: [typeInto('.tool input', 't002'), CARDS] });
  assert.deepEqual(find.results.at(-1), ['KAN-T002']);
});
test('amber stays on the top bar: the board and its lane markers carry none', { skip: !browser }, async () => {
  for (const width of [390, 1500]) assert.deepEqual((await page('/p/KAN/kanban', { width, until: 'Waiting on you', measure: amberOutside(AMBER_ALLOWED) })).measured, []);
});
test('cards show the priority edge for critical and high only', { skip: !browser }, async () => {
  const EDGES = "(() => { const edge = (id) => { const e = document.querySelector('[data-id=\"' + id + '\"] .pri'); return e ? getComputedStyle(e).backgroundColor : null; }; return { critical: edge('KAN-T002'), high: edge('KAN-T001'), medium: edge('KAN-T003') }; })()";
  const { measured } = await page('/p/KAN/kanban', { width: 1500, until: 'KAN-T001', measure: EDGES });
  assert.equal(measured.critical, 'rgb(216, 69, 59)'); assert.notEqual(measured.high, 'rgb(216, 69, 59)'); assert.notEqual(measured.high, 'rgba(0, 0, 0, 0)');
  assert.equal(measured.medium, 'rgba(0, 0, 0, 0)');
});
test('the board shows the project name, never its code', { skip: !browser }, async () => {
  for (const width of [390, 1500]) noCodes((await page('/p/KAN/kanban', { width, until: 'Waiting on you' })).text, `the board at ${width}`);
});
