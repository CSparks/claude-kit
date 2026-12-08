// waiting-board.test.mjs — the start page in a real headless browser against a filled test store: each project shows its newest five
// items with "Show all N" under them, a ticket title is shown in full (never cut in a word), a row of project names reaches every
// project at once, and a ticket file saved with a byte-order mark still counts. A picture of the page is written for the maintainer.
// Run: node --test server/waiting-board.test.mjs

import { test, before, after } from 'node:test';
import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { findBrowser, renderPage } from './browser-dom.mjs';
import { startServer } from './test-server.mjs';

const ROOT = join(dirname(fileURLToPath(import.meta.url)), '..');
const SHOTS = join(ROOT, 'target', 't1821');
const base = mkdtempSync(join(tmpdir(), 'kit-waiting-'));
const home = join(base, 'home');
mkdirSync(home, { recursive: true });
process.env.CLAUDE_HOME = home;

const PAGE_LIMIT_MS = 40000;
const REVIEW_COUNT = 8;
const PREVIEW = 5;
const LONG_TITLE = 'A title that runs well past the old eighty character cut and goes on to name the whole problem and ends with ZEBRA-END';
const BOM = '﻿';

function writeProject(folder, key, tickets) {
  const repo = join(base, 'repos', folder);
  const ai = join(repo, '.ai');
  mkdirSync(join(ai, 'tickets'), { recursive: true });
  writeFileSync(join(ai, 'config.yml'), `ids:\n  key: "${key}"\n  prefix: "${key}-T"\n  pad: 3\n`);
  for (const { n, title, updated, bom } of tickets) {
    const id = `${key}-T${String(n).padStart(3, '0')}`;
    writeFileSync(join(ai, 'tickets', `${id}-t.md`), `${bom ? BOM : ''}---\nid: ${id}\ntitle: "${title}"\ntype: feature\nstatus: review\npriority: high\nupdated: ${updated}\n---\n\nBody.\n`);
  }
  return repo;
}

let server;
before(async () => {
  mkdirSync(SHOTS, { recursive: true });
  const delta = Array.from({ length: REVIEW_COUNT }, (_, i) => ({ n: i + 1, title: i === 5 ? LONG_TITLE : `Delta item ${i + 1}`, updated: `2026-12-0${i + 1}T00:00:00Z` }));
  const echo = [{ n: 1, title: 'Echo item saved with a mark', updated: '2026-11-01T00:00:00Z', bom: true }];
  server = await startServer({ base, registry: { projects: { 'delta-mill': writeProject('delta-mill', 'DLM', delta), 'echo-farm': writeProject('echo-farm', 'ECF', echo) } } });
});
after(async () => {
  await server.stop();
  try { rmSync(base, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 }); } catch { /* the server's files may still be closing */ }
});

const browser = findBrowser();
const page = (opts) => renderPage(browser, server.url('/'), { limitMs: PAGE_LIMIT_MS, until: 'across 2 projects', ...opts });

test('each project shows its newest five with "Show all N"; the rest comes with a click', { skip: !browser }, async () => {
  const { text } = await page({ shot: join(SHOTS, 'waiting-first.png') });
  assert.match(text, new RegExp(`${REVIEW_COUNT + 1} items across 2 projects`));
  for (const n of [8, 7, 6, 5, 4]) assert.match(text, new RegExp(`DLM-T00${n}`), `the newest items include ${n}`);
  assert.doesNotMatch(text, /DLM-T003/, 'older items stay behind the button');
  assert.match(text, new RegExp(`Show all ${REVIEW_COUNT}`));
  const opened = await page({ actions: ["[...document.querySelectorAll('button')].find((b) => b.textContent.startsWith('Show all')).click()"] });
  assert.match(opened.text, /DLM-T001/);
  assert.match(opened.text, new RegExp(`Show the newest ${PREVIEW}`));
});

test('a title is shown in full, and a ticket file saved with a byte-order mark is on the board', { skip: !browser }, async () => {
  const { text } = await page({ actions: ["[...document.querySelectorAll('button')].find((b) => b.textContent.startsWith('Show all')).click()"] });
  assert.ok(text.includes('ZEBRA-END'), 'the title is not cut');
  assert.match(text, /Echo item saved with a mark/);
});

test('a row of project names at the top reaches every project', { skip: !browser }, async () => {
  const { html } = await page();
  assert.match(html, /<nav class="waiting-jump"[\s\S]*Delta Mill[\s\S]*Echo Farm[\s\S]*<\/nav>/);
});
