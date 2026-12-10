// ui-questions-mentions.test.mjs — the Questions and Mentions screens, opened in a real headless browser against a filled test
// store: the project fixed in a project tab and free on the top bar page, list and thread side by side at laptop width and the
// thread opening under the chosen row on a phone, the four question filters, the selection in the address, the mention cards in
// one, two and three columns, and amber only where the design allows it.
// The store: AYD (alpha-yard) asked an answered and an open question and holds two mentions of the maintainer; BWK (beta-works)
// asked one open question and holds one mention.
// Run: node --test server/ui-questions-mentions.test.mjs

import { test, before, after } from 'node:test';
import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { findBrowser, renderPage, renderWidths } from './browser-dom.mjs';
import { AMBER_ALLOWED, amberOutside, assertNoOverflow, layoutProbe } from './layout-probe.mjs';
import { clickText, waitForText } from './page-actions.mjs';
import { startServer } from './test-server.mjs';
import { writeUiStore } from './ui-fixture.mjs';

const base = mkdtempSync(join(tmpdir(), 'kit-qm-'));
const home = join(base, 'home');
mkdirSync(home, { recursive: true });
process.env.CLAUDE_HOME = home;
delete process.env.KIT_USER;
const { addQuestion, answerQuestion } = await import('../hooks/lib/asked-store.mjs');

const PAGE_LIMIT_MS = 40000;
const PROJECTS = [
  { folder: 'alpha-yard', key: 'AYD', displayName: 'Alpha Yard', tickets: [{ status: 'doing' }] },
  { folder: 'beta-works', key: 'BWK', displayName: 'Beta Works', tickets: [{ status: 'doing' }] },
];
const MENTIONS = [['AYD', 'first alpha ping @user'], ['AYD', 'second alpha ping @user'], ['BWK', 'beta ping @user']];
const TICKET_ID = /\b[A-Z]{2,5}-[TDQN]\d+\b/g;
const NARROW = 390;
const WIDE = 1500;

const PROJECT_SELECT = `(() => { const s = document.querySelector('.questions-filters select'); return s && { options: [...s.options].map((o) => o.textContent.trim()) }; })()`;
const LIST_AND_THREAD = `({ rows: document.querySelectorAll('.qm .qrow').length, threadWords: (document.querySelector('.qm .thread .question-words')?.textContent ?? '').trim() })`;

let server;
let Q1;
let BETA_ID;
const url = (path) => server.url(path);
const post = async (path, body) => (await fetch(url(path), { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(body) })).json();

before(async () => {
  const store = join(home, 'claude-kit-asked');
  const ask = (project, words) => addQuestion(store, { project, session: 's', words, message: words });
  const first = ask('alpha-yard', 'alpha question one');
  answerQuestion(store, first.id, { text: 'the first answer' });
  Q1 = first.id;
  ask('alpha-yard', 'alpha question two');
  BETA_ID = ask('beta-works', 'beta question').id;
  server = await startServer({ base, registry: writeUiStore(base, PROJECTS) });
  for (const [key, text] of MENTIONS) await post(`/api/projects/${key}/tickets/${key}-T001/comments`, { text, author: 'claude' });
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

test('a project tab lists only its own questions, with four filters and no project control', { skip: !browser }, async () => {
  const { text, measured } = await page('/p/AYD/questions', { width: WIDE, until: 'question-words', measure: PROJECT_SELECT });
  assert.match(text, /All[\s\S]*Open[\s\S]*New answers[\s\S]*Answered/); assert.doesNotMatch(text, /beta question/);
  assert.equal(measured, null, 'a project tab has no project control'); noCodes(text, 'project questions');
});

test('the top bar page has the project control, listing projects by proper name', { skip: !browser }, async () => {
  const { measured } = await page('/questions', { width: WIDE, until: 'question-words', measure: PROJECT_SELECT });
  assert.ok(measured, 'the free page shows the project control');
  assert.deepEqual(measured.options, ['All projects', 'Alpha Yard (1 open of 2)', 'Beta Works (1 open of 1)']);
  noCodes(measured.options.join(' '), 'the project options');
});

test('a chosen row that is not on the loaded page (another project, or no such id) still shows the list and a thread', { skip: !browser }, async () => {
  for (const sel of [BETA_ID, 'nope']) {
    const { text, measured } = await page(`/p/AYD/questions?sel=${sel}`, { width: WIDE, until: 'question-words', measure: LIST_AND_THREAD });
    assert.equal(measured.rows, 2, `the list holds the project's two rows for sel=${sel}`);
    assert.ok(measured.threadWords.length > 0, `the thread pane is not blank for sel=${sel}`);
    assert.doesNotMatch(text, /Something went wrong|beta question/);
  }
});

test('wide: list left and thread right; narrow: the thread opens under the chosen row', { skip: !browser }, async () => {
  const [narrow, wide] = await renderWidths(browser, url('/p/AYD/questions?sel=' + Q1), [NARROW, WIDE], { until: 'question-words', measure: layoutProbe(['.qm .qlist', '.qm .thread', '.inl']) });
  assert.ok(wide.measured.boxes['.qm .qlist'][0].right <= wide.measured.boxes['.qm .thread'][0].left);
  assert.equal(narrow.measured.boxes['.qm .thread'].length, 0); assert.equal(narrow.measured.boxes['.inl'].length, 1);
  for (const v of [narrow, wide]) assertNoOverflow(v.measured);
});

test('the top bar page filters by project, by proper name', { skip: !browser }, async () => {
  const all = await page('/questions', { width: WIDE, until: 'question-words' });
  assert.match(all.text, /Alpha Yard[\s\S]*Beta Works|Beta Works[\s\S]*Alpha Yard/); noCodes(all.text, 'questions page');
  const beta = await page('/questions?project=beta-works', { width: WIDE, until: 'question-words' });
  assert.match(beta.text, /beta question/); assert.doesNotMatch(beta.text, /alpha question/);
});

test('the filter buttons: Open narrows the list and is marked, All is the default, an address status outside the four marks none', { skip: !browser }, async () => {
  const ON = "[...document.querySelectorAll('.questions-filters .seg button.on')].map((b) => b.textContent.trim())";
  const dflt = await page('/p/AYD/questions', { width: WIDE, until: 'question-words', measure: ON });
  assert.deepEqual(dflt.measured, ['All']); assert.match(dflt.text, /alpha question one/);
  const open = await page('/p/AYD/questions', { width: WIDE, until: 'question-words', actions: [clickText('.questions-filters .seg button', 'Open'), waitForText('1 to 1 of 1')], measure: ON });
  assert.deepEqual(open.measured, ['Open']); assert.doesNotMatch(open.text, /alpha question one/); assert.match(open.text, /alpha question two/);
  const all = await page('/p/AYD/questions?status=all', { width: WIDE, until: 'question-words', measure: ON });
  assert.deepEqual(all.measured, []); assert.match(all.text, /alpha question one/);
});

test('choosing a row puts it in the address and opens its thread', { skip: !browser }, async () => {
  const pick = "[...document.querySelectorAll('.qrow .qhead')].find((b) => b.textContent.includes('alpha question one')).click()";
  const { text, measured } = await page('/p/AYD/questions', { width: WIDE, until: 'question-words', actions: [pick, waitForText('the first answer')], measure: 'location.search' });
  assert.equal(measured, `?sel=${Q1}`); assert.match(text, /the first answer/);
});

test('amber stays off the questions and mentions screens, on a project tab and the top bar page, narrow and wide', { skip: !browser }, async () => {
  for (const [path, until] of [['/p/AYD/questions', 'question-words'], ['/questions', 'question-words'], ['/p/AYD/mentions', 'mcard'], ['/mentions', 'mcard']]) {
    for (const width of [NARROW, WIDE]) assert.deepEqual((await page(path, { width, until, measure: amberOutside(AMBER_ALLOWED) })).measured, [], `${path} at ${width}`);
  }
});

const MENTION_SELECT = `(() => { const s = document.querySelector('.mentions-filters select'); return s && { options: [...s.options].map((o) => o.textContent.trim()), value: s.value }; })()`;
const CARD_BOXES = layoutProbe(['.mg .mcard']);
const MARKED = "[...document.querySelectorAll('.mentions-filters .seg button.on')].map((b) => b.textContent.trim())";

test('a project tab lists only its own mentions, with the two filters and no project control', { skip: !browser }, async () => {
  const { text, measured } = await page('/p/AYD/mentions', { width: WIDE, until: 'mcard', measure: `({ cards: document.querySelectorAll('.mg .mcard').length, select: ${MENTION_SELECT}, marked: ${MARKED} })` });
  assert.deepEqual(measured, { cards: 2, select: null, marked: ['All'] });
  assert.match(text, /2 unread/); assert.match(text, /first alpha ping/); assert.doesNotMatch(text, /beta ping/); noCodes(text, 'project mentions');
});

test('the top bar page lists every mention and chooses a project by proper name', { skip: !browser }, async () => {
  const all = await page('/mentions', { width: WIDE, until: 'mcard', measure: MENTION_SELECT });
  assert.deepEqual(all.measured, { options: ['All projects', 'Alpha Yard (2 unread of 2)', 'Beta Works (1 unread of 1)'], value: '' });
  assert.match(all.text, /Alpha Yard/); assert.match(all.text, /Beta Works/); assert.match(all.text, /3 unread/); noCodes(all.text, 'mentions page');
  const beta = await page('/mentions?project=BWK', { width: WIDE, until: 'mcard', measure: MENTION_SELECT });
  assert.equal(beta.measured.value, 'BWK'); assert.match(beta.text, /beta ping/); assert.doesNotMatch(beta.text, /alpha ping/); assert.match(beta.text, /1 unread/);
});

test('cards: one column at 390, two at 1000, three at 1500, nothing overflows', { skip: !browser }, async () => {
  const views = await renderWidths(browser, url('/mentions'), [NARROW, 1000, WIDE], { until: 'mcard', measure: CARD_BOXES });
  assert.deepEqual(views.map((v) => new Set(v.measured.boxes['.mg .mcard'].map((b) => Math.round(b.left))).size), [1, 2, 3]);
  for (const v of views) assertNoOverflow(v.measured);
});

test('Unread narrows the cards, Mark read settles one, Mark all read clears the project and leaves the others', { skip: !browser }, async () => {
  const receipts = join(base, 'repos', 'alpha-yard', '.ai', 'read-receipts.json');
  const COUNT = "document.querySelectorAll('.mg .mcard').length";
  try {
    const first = await page('/p/AYD/mentions', {
      width: WIDE, until: 'mcard',
      actions: [clickText('.mentions-filters .seg button', 'Unread'), clickText('.mcard button', 'Mark read'), waitForText('1 unread'), COUNT,
        clickText('.mentions-filters .seg button', 'All'), COUNT, clickText('button', 'Mark all read'), waitForText('0 unread')],
      measure: `({ marked: ${MARKED}, cards: ${COUNT}, unreadCards: document.querySelectorAll('.mg .mcard.unread').length })`,
    });
    assert.deepEqual(first.results.filter((r) => typeof r === 'number'), [1, 2], 'Unread shows the one left, All the two');
    assert.deepEqual(first.measured, { marked: ['All'], cards: 2, unreadCards: 0 });
    const counts = (await (await fetch(url('/api/mentions'))).json()).data.projects;
    assert.equal(counts.find((p) => p.key === 'AYD').unread, 0); assert.equal(counts.find((p) => p.key === 'BWK').unread, 1);
  } finally { rmSync(receipts, { force: true }); }
});
