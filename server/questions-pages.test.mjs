// questions-pages.test.mjs — the Questions page holds a long list: the server cuts one page of any size from the matches, the search
// covers every question, message and answer on all pages, and the page answers in well under 300 ms with 5,000 questions. In a real
// headless browser the search field and both filters are on screen at once, "N to M of T", Next and the search work, a page of the
// address opens that page, and a picture of the page is written for the maintainer to look at.
// Run: node --test server/questions-pages.test.mjs

import { test, before, after } from 'node:test';
import assert from 'node:assert/strict';
import { appendFileSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { findBrowser, renderPage } from './browser-dom.mjs';
import { startServer } from './test-server.mjs';

const ROOT = join(dirname(fileURLToPath(import.meta.url)), '..');
const base = mkdtempSync(join(tmpdir(), 'kit-qpages-'));
const home = join(base, 'home');
const store = join(home, 'claude-kit-asked');
mkdirSync(store, { recursive: true });
process.env.CLAUDE_HOME = home;
const { questionsView } = await import('./services/questions.mjs');

const SHOTS = join(ROOT, 'target', 't1821');
const SMALL = 137;
const LARGE = 5000;
const PAGE_LIMIT_MS = 40000;
const ANSWER_LIMIT_MS = 300;
const START = Date.parse('2026-12-01T00:00:00.000Z');
const MINUTE_MS = 60 * 1000;
const PROJECTS = ['alpha-yard', 'beta-works', 'gamma-lab'];
const TOPICS = ['the lane', 'the cache', 'the gate', 'the build', 'the shed'];

function writeLog(dir, count) {
  mkdirSync(dir, { recursive: true });
  const lines = [];
  for (let i = 0; i < count; i += 1) {
    const at = new Date(START + i * MINUTE_MS).toISOString();
    const id = `qa-${i.toString(36).padStart(5, '0')}`;
    const words = `Question ${i} about ${TOPICS[i % TOPICS.length]}: why is it like that?`;
    lines.push(JSON.stringify({ t: 'asked', id, at, project: PROJECTS[i % PROJECTS.length], session: `s${i}`, key: id, words, message: words, source: 'prompt' }));
    if (i % 4 === 0) lines.push(JSON.stringify({ t: 'answered', id, at: new Date(START + i * MINUTE_MS + 1000).toISOString(), session: 'cli', text: `Answer ${i}: it is how it is.` }));
  }
  for (const [n, text] of [[1, 'First reply: it is broken.'], [2, 'Second reply: still broken.'], [3, 'Newest reply: it works again.']]) {
    lines.push(JSON.stringify({ t: 'answered', id: 'qa-00006', at: `2026-12-02T0${n}:00:00.000Z`, session: 'cli', text }));
  }
  lines.push(JSON.stringify({ t: 'answered', id: 'qa-00003', at: '2026-12-05T00:00:00.000Z', session: 'cli', text: 'The rare word is quokka.' }));
  writeFileSync(join(dir, 'events.jsonl'), `${lines.join('\n')}\n`);
}

writeLog(store, SMALL);
const bigStore = join(base, 'big');
writeLog(bigStore, LARGE);

let server;

before(async () => {
  mkdirSync(SHOTS, { recursive: true });
  server = await startServer({ base, registry: { projects: {} } });
});
after(async () => {
  await server.stop();
  try { rmSync(base, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 }); } catch { /* the server's files may still be closing */ }
});

test('a page is cut from the matches: its rows, the total, the number of pages, and a page past the end is the last one', () => {
  const first = questionsView(store, { status: 'all' });
  assert.equal(first.total, SMALL);
  assert.equal(first.pageSize, 25);
  assert.equal(first.pages, 6);
  assert.equal(first.records.length, 25);
  const second = questionsView(store, { status: 'all', page: 2 });
  assert.equal(second.page, 2);
  assert.notEqual(second.records[0].id, first.records[0].id);
  const last = questionsView(store, { status: 'all', page: 99 });
  assert.equal(last.page, 6);
  assert.equal(last.records.length, SMALL - 125);
  assert.equal(questionsView(store, { status: 'all', pageSize: 10 }).pages, 14);
  assert.equal(questionsView(store, { status: 'all', pageSize: 7 }).pageSize, 25, 'a size that is not offered gives the default');
  const everyId = new Set();
  for (let page = 1; page <= 6; page += 1) for (const r of questionsView(store, { status: 'all', page }).records) everyId.add(r.id);
  assert.equal(everyId.size, SMALL, 'the pages together hold every question once');
});

test('the search covers answers and messages on all pages, and the project and status filters narrow it', () => {
  const rare = questionsView(store, { status: 'all', q: '  QUOKKA ' });
  assert.deepEqual(rare.records.map((r) => r.id), ['qa-00003']);
  assert.equal(rare.total, 1);
  const lane = questionsView(store, { status: 'all', q: 'the lane' });
  assert.equal(lane.total, Math.ceil(SMALL / TOPICS.length));
  const beta = questionsView(store, { status: 'all', project: 'beta-works' });
  assert.equal(beta.total, Math.floor(SMALL / PROJECTS.length) + (SMALL % PROJECTS.length > 1 ? 1 : 0));
  assert.ok(questionsView(store, { status: 'answered' }).records.every((r) => r.status === 'answered'));
  assert.equal(questionsView(store, { status: 'all', q: 'no such words anywhere' }).total, 0);
});

test('with 5,000 questions every filter and page answers in under 300 ms, also while the log grows', () => {
  const asks = [{}, { page: 100 }, { q: 'quokka' }, { q: 'why is it like that' }, { project: 'gamma-lab', status: 'open', page: 3 }, { pageSize: 100, page: 20 }, { status: 'answered', q: 'answer 4' }];
  questionsView(bigStore, { status: 'all' });
  for (const ask of asks) {
    const started = performance.now();
    questionsView(bigStore, { status: 'all', ...ask });
    const took = performance.now() - started;
    assert.ok(took < ANSWER_LIMIT_MS, `${JSON.stringify(ask)} took ${took.toFixed(1)} ms`);
  }
  appendFileSync(join(bigStore, 'events.jsonl'), `${JSON.stringify({ t: 'asked', id: 'qa-late', at: '2026-12-31T00:00:00.000Z', project: 'alpha-yard', session: 'late', key: 'late', words: 'A late question', message: 'A late question', source: 'prompt' })}\n`);
  const started = performance.now();
  const grown = questionsView(bigStore, { status: 'all', q: 'late question' });
  assert.equal(grown.total, 1, 'a question recorded after the first read is found');
  assert.ok(performance.now() - started < ANSWER_LIMIT_MS * 2, 'the first read after a change, including the reparse, stays fast');
});

const browser = findBrowser();
const page = (path, opts) => renderPage(browser, server.url(path), { limitMs: PAGE_LIMIT_MS, ...opts });
const typeInto = (text) => `(() => { const input = document.querySelector('.questions-filters input'); Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(input, ${JSON.stringify(text)}); input.dispatchEvent(new Event('input', { bubbles: true })); })()`;
const clickButton = (label) => `[...document.querySelectorAll('button')].find((b) => b.textContent === ${JSON.stringify(label)}).click()`;

test('the page shows the search, both filters and the pager, the first page of 25, then Next and the search work', { skip: !browser }, async () => {
  const opened = await page('/questions?status=all', { until: `1 to 25 of ${SMALL}`, shot: join(SHOTS, 'questions-first-page.png') });
  assert.match(opened.html, /type="search"/);
  assert.match(opened.text, /Project\s+All projects/);
  assert.match(opened.text, new RegExp(`1 to 25 of ${SMALL}`));
  assert.match(opened.text, /Page 1 of 6/);
  assert.match(opened.text, /Alpha Yard \(\d+ open of \d+\)/, 'projects are listed by their proper names');

  const next = await page('/questions?status=all', { until: `1 to 25 of ${SMALL}`, actions: [clickButton('Next')] });
  assert.match(next.text, new RegExp(`26 to 50 of ${SMALL}`));

  const searched = await page('/questions?status=all', { until: `1 to 25 of ${SMALL}`, actions: [typeInto('quokka')], shot: join(SHOTS, 'questions-search.png') });
  assert.match(searched.text, /1 to 1 of 1/);
  assert.match(searched.html, /<mark class="search-hit">quokka<\/mark>/, 'the match is marked');
});

test('a question with several answers shows the newest, and the older ones sit closed under "Earlier answers"', { skip: !browser }, async () => {
  const { text, html } = await page('/questions?status=all&q=question%206%20about', { until: '1 to 1 of 1' });
  assert.match(text, /Newest reply: it works again\./);
  assert.match(text, /Earlier answers \(2\)/);
  assert.doesNotMatch(text, /First reply|Second reply/, 'the older answers are not shown while the group is closed');
  assert.match(html, /<details class="question-earlier">/);
  assert.ok(html.includes('First reply') && html.indexOf('Second reply') < html.indexOf('First reply'), 'the older answers are in the page, the nearer one first');
});

test('the address holds the page and the rows per page; a size chosen is kept by the browser and used when the address has none', { skip: !browser }, async () => {
  const sized = await page('/questions?status=all&page=3&size=10', { until: `21 to 30 of ${SMALL}` });
  assert.match(sized.text, /Page 3 of 14/);
  const chosen = await page('/questions?status=all', { until: `1 to 25 of ${SMALL}`, actions: ["(() => { const s = document.querySelector('.pager-size select'); Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, 'value').set.call(s, '50'); s.dispatchEvent(new Event('change', { bubbles: true })); })()"] });
  assert.match(chosen.text, new RegExp(`1 to 50 of ${SMALL}`));
  const kept = await page('/questions?status=all', { beforeLoad: 'localStorage.setItem("kit:questions-page-size", "10")', until: `1 to 10 of ${SMALL}` });
  assert.match(kept.text, /Page 1 of 14/);
});
