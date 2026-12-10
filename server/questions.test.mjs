// questions.test.mjs — the Questions section of the web UI (KIT-D185): the API lists the maintainer's questions with their
// answers, open ones first, unseen ones marked, filterable; seen is a POST stored on disk; a GET changes nothing; the event
// stream tells an open page about a new question; free text is shown as text, checked in a real headless browser.
// Run: node --test server/questions.test.mjs

import { test, before, after } from 'node:test';
import assert from 'node:assert/strict';
import http from 'node:http';
import { spawn } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { findBrowser, freePort, renderedHtml } from './browser-dom.mjs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const base = mkdtempSync(join(tmpdir(), 'kit-questions-'));
process.env.CLAUDE_PLUGIN_ROOT = join(base, 'plugin');
process.env.CLAUDE_HOME = join(base, 'home');
process.env.KIT_API_AUTOCOMMIT = '0';

const { buildApp } = await import('./app.mjs');
const { resolveConfig } = await import('./config.mjs');
const { createStaticDiscovery } = await import('./services/discovery.mjs');
const { addQuestion, answerQuestion } = await import('../hooks/lib/asked-store.mjs');

const ROOT = join(dirname(fileURLToPath(import.meta.url)), '..');
const store = join(process.env.CLAUDE_HOME, 'claude-kit-asked');
const webDir = join(base, 'web');
mkdirSync(webDir);
const SCRIPT_TEXT = 'Why does <script>document.title = "pwned"</script> run? <img src=x onerror="document.title=1">';
const CALL_LIMIT_MS = 8000;
const PAGE_LIMIT_MS = 60000;

let server;
let port;
const ids = {};
before(async () => {
  const open = addQuestion(store, { project: 'alpha', session: 's1', words: SCRIPT_TEXT, message: SCRIPT_TEXT, at: '2026-12-08T04:00:00.000Z' });
  const seen = addQuestion(store, { project: 'alpha', session: 's1', words: 'Is the cache cold?', message: 'Is the cache cold?', at: '2026-12-08T03:00:00.000Z' });
  const fresh = addQuestion(store, { project: 'beta', session: 's2', words: 'Where did the lane go?', message: 'Where did the lane go? It was here.', at: '2026-12-08T03:30:00.000Z' });
  answerQuestion(store, seen.id, { text: 'Yes, <b>cold</b> since the sweep.', at: '2026-12-08T03:10:00.000Z' });
  answerQuestion(store, fresh.id, { text: 'Behind the bend.', at: '2026-12-08T03:40:00.000Z' });
  Object.assign(ids, { open: open.id, seen: seen.id, fresh: fresh.id });
  const config = resolveConfig({ discovery: createStaticDiscovery([]), dbPath: join(base, 'cache.db'), uiDist: join(ROOT, 'ui', 'dist'), webDir, askedDir: store, feedPollMs: 100 });
  server = http.createServer(buildApp(config));
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  port = server.address().port;
});
after(() => {
  server.closeAllConnections();
  server.close();
  try {
    rmSync(base, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 });
  } catch { /* the page server process may still be closing its files */ }
});

function call(method, path, { headers = {}, body } = {}) {
  return new Promise((resolve, reject) => {
    const req = http.request({ host: '127.0.0.1', port, method, path, agent: false, timeout: CALL_LIMIT_MS, headers: { Host: `127.0.0.1:${port}`, ...headers } }, (res) => {
      let text = '';
      res.on('data', (c) => { text += c; });
      res.on('end', () => resolve({ status: res.statusCode, text, data: text.startsWith('{') ? JSON.parse(text) : null }));
    });
    req.on('timeout', () => req.destroy(new Error(`no answer to ${method} ${path}`)));
    req.on('error', reject);
    req.end(body);
  });
}
const log = () => readFileSync(join(store, 'events.jsonl'), 'utf8');
const post = (path, body, headers = {}) => call('POST', path, { headers: { 'Content-Type': 'application/json', Origin: `http://127.0.0.1:${port}`, ...headers }, body: JSON.stringify(body) });

test('the list: open first, then answered newest first, every project, unseen marked, counts exact', async () => {
  const { data } = await call('GET', '/api/questions');
  const view = data.data;
  assert.deepEqual(view.records.map((r) => r.id), [ids.open, ids.fresh, ids.seen]);
  assert.deepEqual(view.records.map((r) => r.unseen), [false, true, true]);
  assert.equal(view.counts.open, 1);
  assert.equal(view.counts.unseen, 2);
  assert.deepEqual(view.projects.map((p) => [p.name, p.total, p.open]), [['alpha', 2, 1], ['beta', 1, 0]]);
  assert.equal(view.records[0].words, SCRIPT_TEXT, 'free text goes out as written');
});

test('filters: project, status, unseen and a text search narrow the list', async () => {
  const ask = async (query) => (await call('GET', `/api/questions?${query}`)).data.data.records.map((r) => r.id);
  assert.deepEqual(await ask('project=beta'), [ids.fresh]);
  assert.deepEqual(await ask('status=open'), [ids.open]);
  assert.deepEqual(await ask('status=answered&project=alpha'), [ids.seen]);
  assert.deepEqual(await ask('status=unseen'), [ids.fresh, ids.seen]);
  assert.deepEqual(await ask('q=behind%20the%20bend'), [ids.fresh]);
  assert.equal((await call('GET', '/api/questions?status=nonsense')).status, 400);
});

test('a GET changes nothing; seen is a POST from the page that is stored on disk and moves every count', async () => {
  const before = log();
  for (const path of ['/api/questions', '/api/questions/counts', '/api/questions?status=unseen', '/api/questions/seen']) await call('GET', path);
  assert.equal(log(), before, 'GETs left the store as it was');
  assert.equal((await post('/api/questions/seen', { upTo: '2026-12-08T03:40:00.000Z' }, { Origin: 'http://evil.example' })).status, 403);
  assert.equal(log(), before, 'a write from another site left the store as it was');
  assert.equal((await post('/api/questions/seen', { upTo: 'garbage' })).status, 400);
  assert.equal((await post('/api/questions/seen', { upTo: '2999-01-01T00:00:00.000Z' })).status, 400);
  const marked = await post('/api/questions/seen', { upTo: '2026-12-08T03:20:00.000Z' });
  assert.equal(marked.data.data.unseen, 1, 'only the answer up to that time is seen');
  assert.equal((await call('GET', '/api/questions/counts')).data.data.unseen, 1);
  assert.match(log(), /"t":"seen"/);
});

test('the stream sends the counts at once and again when a session records a question', async () => {
  const events = [];
  const req = http.get({ host: '127.0.0.1', port, path: '/api/questions/stream', agent: false, headers: { Host: `127.0.0.1:${port}` } }, (res) => {
    res.setEncoding('utf8');
    res.on('data', (chunk) => { for (const m of chunk.matchAll(/event: counts\ndata: (.*)\n/g)) events.push(JSON.parse(m[1])); });
  });
  const until = async (check) => { for (let i = 0; i < 60 && !check(); i += 1) await new Promise((r) => setTimeout(r, 100)); return check(); };
  assert.ok(await until(() => events.length >= 1), 'counts on connect');
  const total = events[0].total;
  addQuestion(store, { project: 'beta', session: 's3', words: 'Does it update by itself?', message: 'Does it update by itself?' });
  assert.ok(await until(() => events.some((e) => e.total === total + 1)), 'counts again after a new question');
  req.destroy();
});

const stopTree = (child) => (process.platform === 'win32' ? spawn('taskkill', ['/PID', String(child.pid), '/T', '/F'], { windowsHide: true }) : child.kill());

// The page is fetched from the server as its own process: an in-process server would freeze this test's timers while it answers.
function startServerProcess(serverPort) {
  const child = spawn(process.execPath, [join(ROOT, 'server', 'index.mjs')], {
    env: { ...process.env, KIT_SERVER_PORT: String(serverPort), KIT_WEB_CLAUDE_CHECK: 'none', KIT_WEB_IDLE_MS: String(PAGE_LIMIT_MS * 10) },
    windowsHide: true, stdio: ['ignore', 'pipe', 'ignore'],
  });
  return new Promise((resolve, reject) => {
    const limit = setTimeout(() => { stopTree(child); reject(new Error('the server process did not start')); }, CALL_LIMIT_MS);
    child.stdout.on('data', (c) => { if (String(c).includes('listening')) { clearTimeout(limit); resolve(child); } });
    child.on('error', reject);
  });
}

test('free text is shown as text: a script tag in a question never runs (real headless browser)', async (t) => {
  const browser = findBrowser();
  if (!browser) { t.skip('no Chromium-based browser on this machine'); return; }
  const pagePort = await freePort();
  const pageServer = await startServerProcess(pagePort);
  try {
    const dom = await renderedHtml(browser, `http://127.0.0.1:${pagePort}/questions?sel=${ids.seen}`, { until: 'class="question-words"', limitMs: PAGE_LIMIT_MS });
    assert.match(dom, /Your questions/, 'the Questions page rendered');
    assert.match(dom, /class="question-words"/);
    assert.ok(dom.includes('&lt;script&gt;document.title = "pwned"&lt;/script&gt;'), 'the tag is text in the page');
    assert.doesNotMatch(dom, /<script>document\.title/, 'no script element came from a question');
    assert.doesNotMatch(dom, /<img src="x"/, 'no image element came from a question');
    assert.doesNotMatch(dom, /<title>(pwned|1)<\/title>/, 'nothing ran');
    assert.ok(dom.includes('&lt;b&gt;cold&lt;/b&gt;'), 'markup in an answer is text too');
    assert.ok(dom.indexOf('Where did the lane go?') > dom.indexOf('document.title = "pwned"'), 'the open question is above the answered ones');
  } finally {
    stopTree(pageServer);
  }
});
