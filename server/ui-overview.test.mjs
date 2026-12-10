// ui-overview.test.mjs — the project Overview, opened in a real headless browser against a filled test store: its layout at
// phone, laptop and wide widths, its summary line, amber only where the design allows it, and the empty project.
// The store: OVR holds 10 waiting, 6 in progress and 5 to do tickets (one critical), one open question and two unread mentions;
// EMP holds nothing.
// Run: node --test server/ui-overview.test.mjs

import { test, before, after } from 'node:test';
import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { findBrowser, renderPage, renderWidths } from './browser-dom.mjs';
import { AMBER_ALLOWED, amberOutside, assertNoOverflow, layoutProbe } from './layout-probe.mjs';
import { startServer } from './test-server.mjs';
import { writeUiStore } from './ui-fixture.mjs';

const base = mkdtempSync(join(tmpdir(), 'kit-overview-'));
const home = join(base, 'home');
mkdirSync(home, { recursive: true });
process.env.CLAUDE_HOME = home;
delete process.env.KIT_USER;
const { addQuestion } = await import('../hooks/lib/asked-store.mjs');

const PAGE_LIMIT_MS = 40000;
const PRIORITIES = ['high', 'medium', 'low', 'medium', 'critical', 'high', 'low', 'medium', 'high', 'low'];
const review = PRIORITIES.map((priority) => ({ status: 'review', priority }));
const lane = (status, count) => Array.from({ length: count }, () => ({ status, priority: 'medium' }));
const PROJECTS = [
  { folder: 'overview-works', key: 'OVR', displayName: 'Overview Works', tickets: [...review, ...lane('doing', 6), ...lane('todo', 5)] },
  { folder: 'empty-yard', key: 'EMP', displayName: 'Empty Yard', tickets: [] },
];
const CRITICAL_ID = 'OVR-T005';
const TICKET_ID = /\b[A-Z]{2,5}-[TDQN]\d+\b/g;
const SUMMARY_AMBER = '.band .pipe';

let server;
const url = (path) => server.url(path);

before(async () => {
  addQuestion(join(home, 'claude-kit-asked'), { project: 'overview-works', session: 's', words: 'Where is the depot gate?', message: 'Where is the depot gate?' });
  server = await startServer({ base, registry: writeUiStore(base, PROJECTS) });
  for (const text of ['@user look at the first', '@user look at the second']) {
    const response = await fetch(url('/api/projects/OVR/tickets/OVR-T001/comments'), {
      method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ text, author: 'agent-a' }),
    });
    assert.ok(response.ok, `posting a mention answered ${response.status}`);
  }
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

test('1500 wide: three columns, Waiting on you spans both rows, tiles fill the window height', { skip: !browser }, async () => {
  const [v] = await renderWidths(browser, url('/p/OVR'), [1500], { until: 'Waiting on you', measure: layoutProbe(['.ov .panel', '.ov .a-wait', '.body']) });
  const xs = new Set(v.measured.boxes['.ov .panel'].map((b) => Math.round(b.left))); assert.equal(xs.size, 3);
  const others = v.measured.boxes['.ov .panel'].filter((b) => b.left > v.measured.boxes['.ov .a-wait'][0].right);
  assert.ok(Math.abs(v.measured.boxes['.ov .a-wait'][0].height - (others[0].height * 2 + 12)) <= 2);
  assert.ok(v.measured.boxes['.body'][0].bottom >= v.measured.viewportHeight - 1 && v.measured.scrollWidth <= v.measured.viewport);
});

test('1000 wide: two columns (1.5fr, 1fr), Waiting on you spans two of three rows', { skip: !browser }, async () => {
  const [v] = await renderWidths(browser, url('/p/OVR'), [1000], { until: 'Waiting on you', measure: layoutProbe(['.ov .panel', '.ov .a-wait', '.ov .a-ques']) });
  assert.equal(new Set(v.measured.boxes['.ov .panel'].map((b) => Math.round(b.left))).size, 2);
  const lead = v.measured.boxes['.ov .a-wait'][0]; const side = v.measured.boxes['.ov .a-ques'][0];
  assert.ok(Math.abs(lead.width / side.width - 1.5) <= 0.05);
  assert.ok(Math.abs(lead.height - (side.height * 2 + 12)) <= 2);
});

test('390 wide: one column in order Waiting, Questions, Mentions, In progress, Up next; 8 lead rows, 4 others; See all links', { skip: !browser }, async () => {
  const [v] = await renderWidths(browser, url('/p/OVR'), [390], { until: 'Waiting on you', measure: layoutProbe(['.ov .panel h2', '.ov .a-wait .row', '.ov .a-doing .row']) });
  assert.deepEqual(v.measured.boxes['.ov .panel h2'].sort((a, b) => a.top - b.top).map((b) => b.text), ['Waiting on you', 'Questions', 'Mentions', 'In progress', 'Up next']);
  assert.equal(v.measured.boxes['.ov .a-wait .row'].length, 8); assert.equal(v.measured.boxes['.ov .a-doing .row'].length, 4);
  assert.match(v.text, /See all 10 in Kanban/); assert.match(v.text, /See all 6 in Kanban/); assertNoOverflow(v.measured);
});

test('amber appears only where the spec allows it', { skip: !browser }, async () => {
  for (const width of [390, 1500]) assert.deepEqual((await page('/p/OVR', { width, until: 'Waiting on you', measure: amberOutside([...AMBER_ALLOWED, SUMMARY_AMBER]) })).measured, []);
});

test('the summary line: 21 open, 6 in progress · 5 to do, one colored segment', { skip: !browser }, async () => {
  const AMBER_SEGMENTS = "[...document.querySelectorAll('.band .pipe i')].filter((i) => getComputedStyle(i).backgroundColor === 'rgb(242, 169, 0)').length";
  const { text, measured } = await page('/p/OVR', { until: 'Waiting on you', measure: AMBER_SEGMENTS });
  assert.match(text, /21\s*open/); assert.match(text, /6 in progress · 5 to do/); assert.equal(measured, 1);
});

test("an empty project's Overview: 0 open, every panel says Nothing here", { skip: !browser }, async () => {
  const { text } = await page('/p/EMP', { until: 'Waiting on you' });
  assert.match(text, /0\s*open/); assert.equal(text.match(/Nothing here/g).length, 5); assert.doesNotMatch(text, /NaN/);
});

test('Overview shows the project name, never its code', { skip: !browser }, async () => noCodes((await page('/p/OVR', { until: 'Waiting on you' })).text, 'the Overview'));

const ROWS = `(() => {
  const hrefs = (selector) => [...document.querySelectorAll(selector)].map((a) => a.getAttribute('href'));
  const first = document.querySelector('.ov .a-wait .row');
  return {
    wait: hrefs('.ov .a-wait .row'), questions: hrefs('.ov .a-ques .row'), mentions: hrefs('.ov .a-ment .row'),
    leadFirst: first.textContent, leadMarker: getComputedStyle(first.querySelector('.pri')).backgroundColor,
    ticketAges: document.querySelectorAll('.ov .a-wait .age, .ov .a-doing .age, .ov .a-next .age').length,
    questionAge: document.querySelector('.ov .a-ques .age').textContent, mentionAge: document.querySelector('.ov .a-ment .age').textContent,
    mentionLabels: [...document.querySelectorAll('.ov .a-ment .tid')].map((e) => e.textContent),
  };
})()`;
test('rows: the critical ticket leads in red, rows link to their record, question and mention rows carry an age', { skip: !browser }, async () => {
  const { measured: m } = await page('/p/OVR', { width: 1500, until: 'Waiting on you', measure: ROWS });
  assert.match(m.leadFirst, new RegExp(CRITICAL_ID)); assert.equal(m.leadMarker, 'rgb(216, 69, 59)');
  assert.equal(m.wait[0], `/p/OVR/t/${CRITICAL_ID}`);
  assert.equal(m.questions.length, 1); assert.match(m.questions[0], /^\/p\/OVR\/questions\?sel=./);
  assert.equal(m.mentions.length, 2); for (const href of m.mentions) assert.match(href, /^\/p\/OVR\/t\/OVR-T001#comment-\d+$/);
  assert.deepEqual(m.mentionLabels, ['@agent-a', '@agent-a']);
  assert.equal(m.ticketAges, 0); assert.match(m.questionAge, /ago$/); assert.match(m.mentionAge, /ago$/);
});
