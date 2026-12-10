// ui-ticket.test.mjs — the ticket page in a real headless browser against a filled test store: closing stays out of the web UI
// (a ticket in review offers Send back and no Accept & close; a closed one still offers Reopen), and the page carries no amber
// (a warm hue in any colour, incl. ::before / ::after, the send-back box and an unread @mention comment). AYD holds one ticket
// per status: T001 to do, T002 in progress, T003 waiting on the viewer, T004 done.
// Run: node --test server/ui-ticket.test.mjs

import { test, before, after } from 'node:test';
import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { findBrowser, renderPage } from './browser-dom.mjs';
import { AMBER_ALLOWED, amberOutside, warmOutside } from './layout-probe.mjs';
import { clickText, waitForText } from './page-actions.mjs';
import { startServer } from './test-server.mjs';
import { writeUiStore } from './ui-fixture.mjs';

const base = mkdtempSync(join(tmpdir(), 'kit-ticket-'));
const home = join(base, 'home');
mkdirSync(home, { recursive: true });
process.env.CLAUDE_HOME = home;
delete process.env.KIT_USER;

const PAGE_LIMIT_MS = 40000;
const PROJECTS = [{ folder: 'alpha-yard', key: 'AYD', displayName: 'Alpha Yard', tickets: [{ status: 'todo' }, { status: 'doing' }, { status: 'review' }, { status: 'done' }] }];

let server;
const url = (path) => server.url(path);
before(async () => { server = await startServer({ base, registry: writeUiStore(base, PROJECTS) }); });
after(async () => {
  await server.stop();
  try { rmSync(base, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 }); } catch { /* the server's files may still be closing */ }
});

const browser = findBrowser();
const page = (path, opts) => renderPage(browser, url(path), { limitMs: PAGE_LIMIT_MS, ...opts });
const post = (path, body) => fetch(url(path), { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) });

const AMBER = `({ lamp: ${amberOutside(AMBER_ALLOWED)}, warm: ${warmOutside(AMBER_ALLOWED)} })`;

test('a ticket waiting on the viewer offers Send back and no Accept & close; a closed one offers Reopen', { skip: !browser }, async () => {
  const waiting = await page('/p/AYD/t/AYD-T003', { until: 'alpha ticket 3' });
  assert.match(waiting.text, /Send back/);
  assert.ok(!waiting.text.includes('Accept & close'), 'closing is offered on the ticket page');
  const done = await page('/p/AYD/t/AYD-T004', { until: 'alpha ticket 4' });
  assert.match(done.text, /Reopen/);
});

test('the ticket page shows no amber: plain, with the send-back box open, and with an unread @mention comment', { skip: !browser }, async () => {
  const { alias } = (await (await fetch(url('/api/me'))).json()).data;
  assert.equal((await post('/api/projects/AYD/tickets/AYD-T002/comments', { text: `please look @${alias}`, author: 'claude' })).status, 201);
  const todo = await page('/p/AYD/t/AYD-T001', { until: 'alpha ticket 1', measure: AMBER });
  assert.deepEqual(todo.measured, { lamp: [], warm: [] });
  const sendBack = await page('/p/AYD/t/AYD-T003', { until: 'alpha ticket 3', actions: [clickText('.status-buttons button', 'Send back'), waitForText('Reason for')], measure: AMBER });
  assert.deepEqual(sendBack.measured, { lamp: [], warm: [] });
  const unread = await page('/p/AYD/t/AYD-T002', { until: 'please look', measure: `({ unread: document.querySelectorAll('.activity-comment.unread').length, ...${AMBER} })` });
  assert.equal(unread.measured.unread, 1, 'the mention comment shows as unread');
  assert.deepEqual({ lamp: unread.measured.lamp, warm: unread.measured.warm }, { lamp: [], warm: [] });
});
