// ui-all-views.test.mjs — every view of the web UI, opened at phone and desktop width in a real headless browser against a filled
// test store: nothing overflows, no project's letter code shows, and no warm hue (amber, orange, brown) shows outside the top bar,
// the Overview Waiting on you panel and the summary bar's Waiting segment. Each view is read only once its own content is in the
// page, so a blank page cannot pass. AYD holds one ticket per status (T001 to do, T002 in progress, T003 waiting, T004 done).
// Run: node --test server/ui-all-views.test.mjs

import { test, before, after } from 'node:test';
import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { findBrowser, renderPage, renderWidths } from './browser-dom.mjs';
import { AMBER_ALLOWED, amberOutside, assertInside, assertNoOverflow, layoutProbe, warmOutside } from './layout-probe.mjs';
import { waitForText } from './page-actions.mjs';
import { startServer } from './test-server.mjs';
import { writeUiStore } from './ui-fixture.mjs';

const base = mkdtempSync(join(tmpdir(), 'kit-allviews-'));
const home = join(base, 'home');
mkdirSync(home, { recursive: true });
process.env.CLAUDE_HOME = home;
const { addQuestion, answerQuestion } = await import('../hooks/lib/asked-store.mjs');

const PAGE_LIMIT_MS = 40000;
const WIDTHS = [390, 1500];
const PROJECTS = [
  { folder: 'alpha-yard', key: 'AYD', tickets: [{ status: 'todo' }, { status: 'doing' }, { status: 'review' }, { status: 'done' }] },
  { folder: 'beta-works', key: 'BWK', tickets: [{ status: 'todo' }, { status: 'review' }] },
];
const EXPAND_ALL_BOARDS = PROJECTS.map((p) => `localStorage.setItem('ck.all.collapsed.${p.key}', '0')`).join(';');
const MEASURE = `({ ...${layoutProbe([])}, amber: ${amberOutside(AMBER_ALLOWED)}, warm: ${warmOutside(AMBER_ALLOWED)} })`;
const TICKET_ID = /\b[A-Z]{2,5}-[TDQN]\d+\b/g;

const VIEWS = [
  ['/', 'across 2 projects'],
  ['/all', 'data-id="AYD-T001"'],
  ['/questions', 'Where is the yard gate?'],
  ['/mentions', 'No @mentions'],
  ['/p/AYD', 'alpha ticket 3'],
  ['/p/AYD/kanban', 'data-id="AYD-T003"'],
  ['/p/AYD/questions', 'Where is the yard gate?'],
  ['/p/AYD/mentions', 'No @mentions'],
  ['/p/AYD/settings', 'Display title'],
  ['/p/AYD/t/AYD-T001', 'alpha ticket 1'],
];

let server;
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

test('All boards shows four named lanes per project, stacked at 390 and side by side at 1500', { skip: !browser }, async () => {
  const views = await renderWidths(browser, server.url('/all'), WIDTHS, { limitMs: PAGE_LIMIT_MS, until: 'data-id="AYD-T001"', beforeLoad: EXPAND_ALL_BOARDS, actions: [waitForText('BWK-T002')], measure: layoutProbe(['.kb-all .kcol', '.kb-all .kh']) });
  for (const v of views) {
    assert.equal(v.measured.boxes['.kb-all .kh'].length, PROJECTS.length * 4, `${v.width}: every lane head shows`);
    assertInside(v.measured, '.kb-all .kcol');
  }
  const lefts = (v) => new Set(v.measured.boxes['.kb-all .kcol'].slice(0, 4).map((b) => Math.round(b.left)));
  assert.equal(lefts(views[0]).size, 1, 'lanes stack in one column at 390');
  assert.equal(lefts(views[1]).size, 4, 'lanes sit side by side at 1500');
});

const OPEN_BETA = "[...document.querySelectorAll('.project-section-head')].find((e) => e.textContent.includes('Beta Works')).click()";
test('All boards sections start collapsed and open on a click; an empty Done lane claims no time window', { skip: !browser }, async () => {
  const r = await renderPage(browser, server.url('/all'), { limitMs: PAGE_LIMIT_MS, until: 'class="project-section', actions: ["document.querySelectorAll('.kcard').length", OPEN_BETA, waitForText('BWK-T002')], measure: "({ expanded: document.querySelector('.project-section-head[aria-expanded=true]')?.textContent ?? '', cards: document.querySelectorAll('.kcard').length })" });
  assert.equal(r.results[0], 0, 'no card shows while every section is collapsed');
  assert.equal(r.results[2], true, 'the cards show once the section opens');
  assert.match(r.measured.expanded, /Beta Works/);
  assert.equal(r.measured.cards, 2);
  assert.match(r.text, /1 waiting/); assert.doesNotMatch(r.text, /in review|Nothing closed/);
  assert.match(r.text, /Done\s*0\s*No tickets/);
});

for (const [path, marker] of VIEWS) {
  test(`${path} at 390 and 1500: its content shows, no overflow, no project code, no amber or warm hue outside the allowed areas`, { skip: !browser }, async () => {
    const views = await renderWidths(browser, server.url(path), WIDTHS, { limitMs: PAGE_LIMIT_MS, until: marker, beforeLoad: EXPAND_ALL_BOARDS, measure: MEASURE });
    for (const v of views) {
      const label = `${path} at ${v.width}`;
      assert.ok(v.html.includes(marker), `${label} never showed ${marker}`);
      assertNoOverflow(v.measured);
      const stripped = v.text.replace(TICKET_ID, '');
      for (const { key } of PROJECTS) assert.doesNotMatch(stripped, new RegExp(`\\b${key}\\b`), `${label} shows the code ${key} outside a ticket id`);
      assert.deepEqual(v.measured.amber, [], `${label}: amber`);
      assert.deepEqual(v.measured.warm, [], `${label}: warm hue`);
    }
  });
}
