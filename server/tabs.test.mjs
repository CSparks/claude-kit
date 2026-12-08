// tabs.test.mjs — every view of the web UI, opened in a real headless browser against a filled test store, shows what the store
// holds and never a project's letter code (KIT-T1838, KIT-D186). The real entry point runs as its own process, as published.
// The store: three projects whose folder names differ from their codes (a fourth has a broken ticket file), one pinned project
// that no longer exists, and one question. A tab that shows nothing, fewer items than the store holds, or a code fails.
// Run: node --test server/tabs.test.mjs

import { test, before, after } from 'node:test';
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { findBrowser, freePort, renderPage } from './browser-dom.mjs';

const ROOT = join(dirname(fileURLToPath(import.meta.url)), '..');
const base = mkdtempSync(join(tmpdir(), 'kit-tabs-'));
const home = join(base, 'home');
mkdirSync(home, { recursive: true });
process.env.CLAUDE_HOME = home;
const { addQuestion, answerQuestion } = await import('../hooks/lib/asked-store.mjs');

const PAGE_LIMIT_MS = 40000;
const START_LIMIT_MS = 15000;
const PINS = JSON.stringify(['AYD', 'GONE']);
const PROJECTS = [
  { folder: 'alpha-yard', key: 'AYD', name: 'Alpha Yard', statuses: ['todo', 'todo', 'doing', 'doing', 'review', 'review', 'done'] },
  { folder: 'beta-works', key: 'BWK', name: 'Beta Works', statuses: ['todo', 'doing', 'review'] },
  { folder: 'gamma-lab', key: 'GLB', name: 'Gamma Lab', statuses: [] },
  { folder: 'bad-store', key: 'BAD', name: 'Bad Store', statuses: [], broken: true },
];
const TICKET_ID = /\b[A-Z]{2,5}-[TDQN]\d+\b/g;

let server;
let port;
const url = (path) => `http://127.0.0.1:${port}${path}`;
const stopTree = (child) => (process.platform === 'win32' ? spawn('taskkill', ['/PID', String(child.pid), '/T', '/F'], { windowsHide: true }) : child.kill());
const noIds = (text) => text.replace(TICKET_ID, '');

function writeProject({ folder, key, statuses, broken }) {
  const repo = join(base, 'repos', folder);
  const ai = join(repo, '.ai');
  mkdirSync(join(ai, 'tickets'), { recursive: true });
  writeFileSync(join(ai, 'config.yml'), `statuses:\n  flow: [todo, doing, review, done]\n  human_only: [done]\nids:\n  key: "${key}"\n  prefix: "${key}-T"\n  pad: 3\n`);
  statuses.forEach((status, i) => {
    const id = `${key}-T${String(i + 1).padStart(3, '0')}`;
    writeFileSync(join(ai, 'tickets', `${id}-t.md`), `---\nid: ${id}\ntitle: ${folder.split('-')[0]} ticket ${i + 1}\ntype: feature\nstatus: ${status}\npriority: high\n---\n\n## Description\nBody ${i + 1}.\n`);
  });
  if (broken) writeFileSync(join(ai, 'tickets', `${key}-T001-broken.md`), 'no front matter at all, just words\n');
  return repo;
}

before(async () => {
  const registry = { projects: Object.fromEntries(PROJECTS.map((p) => [p.folder, writeProject(p)])) };
  const registryFile = join(base, 'registry.json');
  writeFileSync(registryFile, JSON.stringify(registry));
  const asked = addQuestion(join(home, 'claude-kit-asked'), { project: 'alpha-yard', session: 's', words: 'Where is the yard gate?', message: 'Where is the yard gate?' });
  answerQuestion(join(home, 'claude-kit-asked'), asked.id, { text: 'Behind the shed.' });
  port = await freePort();
  server = spawn(process.execPath, [join(ROOT, 'server', 'index.mjs')], {
    env: { ...process.env, CLAUDE_KIT_REGISTRY: registryFile, CLAUDE_PLUGIN_ROOT: join(base, 'plugin'), KIT_SERVER_PORT: String(port), KIT_WEB_CLAUDE_CHECK: 'none' },
    cwd: base, windowsHide: true, stdio: ['ignore', 'pipe', 'ignore'],
  });
  await new Promise((resolve, reject) => {
    const limit = setTimeout(() => reject(new Error('the server did not start')), START_LIMIT_MS);
    server.stdout.on('data', (c) => { if (String(c).includes('listening')) { clearTimeout(limit); resolve(); } });
  });
});
after(async () => {
  stopTree(server);
  await new Promise((resolve) => setTimeout(resolve, 500));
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
  const { text } = await page('/', { until: 'across 2 projects', actions: ["document.querySelector('.dropdown-trigger').click()"] });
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
