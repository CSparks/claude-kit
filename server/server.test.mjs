#!/usr/bin/env node
// Route-level tests for the KIT-T131 API. Drives the REAL Express app over HTTP against a
// THROWAWAY fixture project store (never the real registry or the real cache): the DB path is
// redirected under a temp CLAUDE_PLUGIN_ROOT and discovery is a static fixture. Proves the
// cache-READ / markdown-WRITE round-trip end to end — a POSTed comment is durable in markdown
// and shows up on the next cache-served GET — plus the guards (human_only, evidence floor) and
// the 127.0.0.1-only bind. Registered in the kit's `npm test`.

import { test, after } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, mkdirSync, writeFileSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { basename, join } from 'node:path';
import { readableName } from '../hooks/lib/project-name.mjs';

// Isolate the cache path (CLAUDE_PLUGIN_ROOT drives defaultDbPath) and the registry BEFORE any
// module reads them at call time.
const pluginRoot = mkdtempSync(join(tmpdir(), 'kit-api-plugin-'));
process.env.CLAUDE_PLUGIN_ROOT = pluginRoot;

const { defaultDbPath } = await import('../scripts/hydrate-db.mjs');
const { buildApp } = await import('./app.mjs');
const { createStaticDiscovery } = await import('./services/discovery.mjs');
const { resolveConfig } = await import('./config.mjs');

const cleanups = [pluginRoot];
function tmp(prefix) {
  const d = mkdtempSync(join(tmpdir(), prefix));
  cleanups.push(d);
  return d;
}

const CONFIG_YML = `classifications:
  feature: { routes_to: backlog }
  question: { routes_to: questions }
statuses:
  flow: [todo, doing, review, done]
  human_only: [done]
  off_board: [superseded]
uat:
  default: required
history:
  archive_done_to: tickets/archive
  events: [created, status, comment, decision, blocker, unblocked, fixed, regressed]
ids:
  key: "TST"
  prefix: "TST-T"
  pad: 3
`;

const ticketDoc = (id, { ac, notes }) => `---
id: ${id}
title: seed ${id}
type: feature
status: doing
priority: high
milestone: M1
links: []
supersedes:
superseded_by:
---

## Description
Seed description for ${id}.

## Acceptance Criteria
${ac}

## Notes
${notes}

## History
- [2026-07-23 10:00] (created) feature — seed ${id}
`;

// ---- fixture: an in-repo project store the write path can mutate ----
function makeFixture() {
  const root = tmp('kit-api-fix-');
  const ai = join(root, '.ai');
  for (const d of ['tickets/archive', 'questions', 'decisions', 'inbox']) mkdirSync(join(ai, d), { recursive: true });
  writeFileSync(join(ai, 'config.yml'), CONFIG_YML);
  writeFileSync(join(ai, 'tickets', 'TST-T001-seed.md'),
    ticketDoc('TST-T001', { ac: '- [x] first criterion\n- [ ] second criterion', notes: 'initial progress note.' }));
  writeFileSync(join(ai, 'tickets', 'TST-T002-seed.md'),
    ticketDoc('TST-T002', { ac: '- [ ] only criterion', notes: 'no evidence here.' }));
  writeFileSync(join(ai, 'tickets', 'TST-T003-seed.md'),
    ticketDoc('TST-T003', { ac: '- [ ] verified', notes: 'verified via scripts/sample.test.mjs — suite green.' }));
  writeFileSync(join(ai, 'questions', 'TST-Q001-q.md'), '---\nid: TST-Q001\ntitle: a question\nstatus: open\n---\n');
  writeFileSync(join(ai, 'decisions', 'TST-D001-d.md'), '---\nid: TST-D001\ntitle: a decision\ndate: 2026-07-23\n---\n');
  writeFileSync(join(ai, 'inbox', '2026-07-23-1000-a-cap.md'), '(bug) something to triage\n');
  return root;
}

// ---- fixture: a central notebook for the waiting board (survey discovery) ----
function makeWaitingRegistry() {
  const dataRoot = tmp('kit-api-data-');
  const nb = join(dataRoot, 'projects', 'wtproj');
  mkdirSync(join(nb, 'tickets'), { recursive: true });
  writeFileSync(join(nb, 'config.yml'), 'ids:\n  key: "WT"\n  prefix: "WT-T"\n  pad: 3\n');
  writeFileSync(join(nb, 'tickets', 'WT-T001-r.md'),
    '---\nid: WT-T001\ntitle: waiting item\nstatus: review\n---\n');
  const reg = join(tmp('kit-api-reg-'), 'registry.json');
  writeFileSync(reg, JSON.stringify({ dataRoot, projects: {} }));
  return reg;
}

process.env.CLAUDE_KIT_REGISTRY = makeWaitingRegistry();

const fixtureRoot = makeFixture();
// The API reads the shared cache through dbOpen, which represents REGISTERED projects only
// (KIT-T164) — an unregistered store is served from the markdown scan instead, and the cache-
// backed endpoints have nothing to answer from. A real served project is registered, so the
// fixture is too; it goes in the same throwaway registry, never the machine's.
{
  const reg = JSON.parse(readFileSync(process.env.CLAUDE_KIT_REGISTRY, 'utf8'));
  reg.projects['test-proj'] = fixtureRoot;
  writeFileSync(process.env.CLAUDE_KIT_REGISTRY, JSON.stringify(reg));
}
const discovery = createStaticDiscovery([
  { key: 'TST', name: 'test-proj', root: fixtureRoot, aiDir: join(fixtureRoot, '.ai') },
]);
const config = {
  host: '127.0.0.1',
  port: 0,
  corsOrigin: 'http://localhost:5173',
  dbPath: defaultDbPath(),
  hydrateRoot: fixtureRoot,
  discovery,
};

const app = buildApp(config);
const server = app.listen(0, '127.0.0.1');
await new Promise((r) => server.once('listening', r));
const base = `http://127.0.0.1:${server.address().port}`;

after(() => {
  server.close();
  for (const d of cleanups) { try { rmSync(d, { recursive: true, force: true }); } catch { /* best-effort */ } }
});

async function get(path, headers) {
  const res = await fetch(base + path, { headers });
  return { status: res.status, headers: res.headers, body: await res.json() };
}
async function post(path, payload) {
  const res = await fetch(base + path, {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify(payload),
  });
  return { status: res.status, body: await res.json() };
}

// ---- binding + CORS config ----
test('binds 127.0.0.1 only + CORS scoped to the Vite origin', async () => {
  assert.equal(config.host, '127.0.0.1');
  assert.equal(resolveConfig().host, '127.0.0.1');
  assert.equal(server.address().address, '127.0.0.1');
  const r = await get('/health', { origin: 'http://localhost:5173' });
  assert.equal(r.status, 200);
  assert.equal(r.headers.get('access-control-allow-origin'), 'http://localhost:5173');
});

test('GET /health reports ok', async () => {
  const r = await get('/health');
  assert.equal(r.status, 200);
  assert.equal(r.body.data.status, 'ok');
});

// ---- resolved viewer identity (KIT-T145) ----
test('GET /api/me returns the resolved alias', async () => {
  const r = await get('/api/me');
  assert.equal(r.status, 200);
  assert.equal(typeof r.body.data.alias, 'string');
  assert.ok(r.body.data.alias.length > 0, 'alias is non-empty');
});

// ---- reads served from the cache ----
test('GET /api/projects lists the adopted project with open/review counts', async () => {
  const r = await get('/api/projects');
  assert.equal(r.status, 200);
  const tst = r.body.data.find((p) => p.key === 'TST');
  assert.ok(tst, 'TST project present');
  assert.equal(tst.name, 'test-proj');
  assert.equal(tst.openCount, 3);
  assert.equal(tst.reviewCount, 0);
  assert.ok('lastActivity' in tst, 'the row carries the project\'s last activity stamp');
  assert.ok(tst.lastActivity === null || /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}/.test(tst.lastActivity), `lastActivity is a stamp or null, got ${tst.lastActivity}`);
  // The store's own taxonomy travels with the row so a create form can't offer a type the server
  // would reject (KIT-T153) — read from THIS project's config.yml, not a client-side copy. Only
  // BOARD-bound classifications: `question` routes to the questions store, so it is not a ticket type.
  assert.deepEqual(tst.types, ['feature']);
  assert.deepEqual(tst.priorities, ['critical', 'high', 'medium', 'low']);
});

test('GET /api/projects/:key/tickets lists tickets, ?status filters', async () => {
  const all = await get('/api/projects/TST/tickets');
  assert.equal(all.status, 200);
  const ids = all.body.data.map((t) => t.id);
  assert.deepEqual(ids, ['TST-T001', 'TST-T002', 'TST-T003']);
  const doing = await get('/api/projects/TST/tickets?status=doing');
  assert.equal(doing.body.data.length, 3);
  const review = await get('/api/projects/TST/tickets?status=review');
  assert.equal(review.body.data.length, 0);
});

test('GET /api/projects/:key/tickets/:id returns frontmatter + AC checked state + sections', async () => {
  const r = await get('/api/projects/TST/tickets/TST-T001');
  assert.equal(r.status, 200);
  assert.equal(r.body.meta.cached, true);
  const d = r.body.data;
  assert.equal(d.id, 'TST-T001');
  assert.equal(d.status, 'doing');
  assert.equal(d.milestone, 'M1');
  assert.match(d.description, /Seed description for TST-T001/);
  // `index` is the criterion's addressing key for the tick/untick endpoints (KIT-T153) — the
  // payload states it rather than leaving the client to trust array order.
  assert.deepEqual(d.acceptanceCriteria, [
    { index: 0, text: 'first criterion', checked: true },
    { index: 1, text: 'second criterion', checked: false },
  ]);
  assert.match(d.notes, /initial progress note/);
  assert.ok(d.history.some((h) => h.event === 'created'));
  assert.deepEqual(d.comments, []);
  // remoteUrl is exposed for commit-sha chips (KIT-T148); null here since the fixture is not a git repo.
  assert.ok('remoteUrl' in d, 'detail DTO exposes remoteUrl');
  assert.equal(d.remoteUrl, null);
});

test('GET list endpoints for questions / decisions / inbox', async () => {
  const q = await get('/api/projects/TST/questions');
  assert.ok(q.body.data.some((x) => x.id === 'TST-Q001'));
  const dec = await get('/api/projects/TST/decisions');
  assert.ok(dec.body.data.some((x) => x.id === 'TST-D001'));
  const inbox = await get('/api/projects/TST/inbox');
  assert.ok(inbox.body.data.length >= 1);
});

// ---- markdown-WRITE → cache-READ round-trip ----
test('POST comment is durable in markdown and shows on the next cache-served GET', async () => {
  const posted = await post('/api/projects/TST/tickets/TST-T001/comments', { text: 'please review @bob', author: 'user' });
  assert.equal(posted.status, 201);
  assert.equal(posted.body.data.ref, 'TST-T001#1');
  assert.deepEqual(posted.body.data.mentions, ['bob']);

  const detail = await get('/api/projects/TST/tickets/TST-T001?agent=bob');
  assert.equal(detail.body.data.comments.length, 1);
  const c = detail.body.data.comments[0];
  assert.equal(c.text, 'please review @bob');
  assert.equal(c.author, 'user');
  assert.deepEqual(c.mentions, ['bob']);
  assert.equal(c.unread, true); // @bob hasn't acked
});

test('POST status (allowed transition) round-trips through the cache', async () => {
  const posted = await post('/api/projects/TST/tickets/TST-T003/status', { status: 'review', agent: 'claude' });
  assert.equal(posted.status, 200);
  assert.equal(posted.body.data.to, 'review');
  const detail = await get('/api/projects/TST/tickets/TST-T003');
  assert.equal(detail.body.data.status, 'review');
  const projects = await get('/api/projects');
  assert.equal(projects.body.data.find((p) => p.key === 'TST').reviewCount, 1);
});

// ---- guards return a typed 4xx, never a 500 ----
test('POST status to a human_only state is refused with 403', async () => {
  const r = await post('/api/projects/TST/tickets/TST-T001/status', { status: 'done', agent: 'claude' });
  assert.equal(r.status, 403);
  assert.equal(r.body.error.code, 'human_only');
  assert.match(r.body.error.message, /human_only|--human/);
});

test('POST status to the closing state without test evidence is refused with 422', async () => {
  const r = await post('/api/projects/TST/tickets/TST-T002/status', { status: 'review', agent: 'claude' });
  assert.equal(r.status, 422);
  assert.equal(r.body.error.code, 'evidence_floor');
});

// ---- not-found mapping ----
test('unknown project → 404, unknown ticket → 404', async () => {
  assert.equal((await get('/api/projects/ZZZ/tickets')).status, 404);
  assert.equal((await get('/api/projects/TST/tickets/TST-T999')).status, 404);
});

// ---- cross-project @mention inbox (KIT-T146) — mention → unread → ack → gone from the count ----
test('GET /api/mentions surfaces a mention, POST ack clears it from the unread count', async () => {
  // Seed a comment @mentioning a unique agent so this test doesn't collide with other fixtures.
  const posted = await post('/api/projects/TST/tickets/TST-T002/comments', { text: 'ping @menttester take a look', author: 'user' });
  assert.equal(posted.status, 201);

  const before = await get('/api/mentions?agent=menttester');
  assert.equal(before.status, 200);
  const mine = before.body.data.mentions.filter((m) => m.projectKey === 'TST');
  assert.equal(mine.length, 1, 'exactly the one seeded mention');
  const m = mine[0];
  assert.equal(m.id, 'TST-T002');
  assert.equal(m.unread, true);
  assert.match(m.excerpt, /take a look/);
  assert.equal(before.body.data.unreadCount, 1);

  const acked = await post('/api/mentions/ack', { projectKey: 'TST', ref: m.ref, agent: 'menttester' });
  assert.equal(acked.status, 200);
  assert.equal(acked.body.data.ref, m.ref);

  const after = await get('/api/mentions?agent=menttester');
  assert.equal(after.body.data.unreadCount, 0, 'acked mention no longer counts');
  const still = after.body.data.mentions.find((x) => x.ref === m.ref);
  assert.ok(still, 'the mention still shows in the list');
  assert.equal(still.unread, false, 'but now marked read (sinks below unread)');
});

test('POST /api/mentions/ack-all clears every remaining unread mention', async () => {
  await post('/api/projects/TST/tickets/TST-T001/comments', { text: 'also @bulkacker please', author: 'user' });
  const before = await get('/api/mentions?agent=bulkacker');
  assert.ok(before.body.data.unreadCount >= 1);
  const res = await post('/api/mentions/ack-all', { agent: 'bulkacker' });
  assert.equal(res.status, 200);
  assert.ok(res.body.data.acked >= 1);
  const after = await get('/api/mentions?agent=bulkacker');
  assert.equal(after.body.data.unreadCount, 0);
});

// ---- send-back requires a comment (KIT-T147) ----
test('POST status backward without a comment → 422; with one, the comment lands then status + a mention', async () => {
  // TST-T003 was moved doing→review by the allowed-transition test above; review→doing is backward.
  const bare = await post('/api/projects/TST/tickets/TST-T003/status', { status: 'doing', agent: 'user' });
  assert.equal(bare.status, 422);
  assert.equal(bare.body.error.code, 'send_back_needs_comment');

  const withReason = await post('/api/projects/TST/tickets/TST-T003/status', {
    status: 'doing', agent: 'user', comment: { text: 'needs fix X before review' },
  });
  assert.equal(withReason.status, 200);
  assert.equal(withReason.body.data.to, 'doing');

  // The reason is a durable comment that auto-@mentions the agent who should pick the work back up.
  const detail = await get('/api/projects/TST/tickets/TST-T003');
  assert.equal(detail.body.data.status, 'doing');
  const c = detail.body.data.comments.find((x) => /needs fix X/.test(x.text));
  assert.ok(c, 'send-back comment is durable');
  assert.ok(c.mentions.length >= 1, 'auto-@mentions an agent');
  const target = c.mentions[0];

  // …so it surfaces in that agent's cross-project mention inbox (the KIT-T130 loop, reversed).
  const mentions = await get(`/api/mentions?agent=${target}`);
  assert.ok(
    mentions.body.data.mentions.some((m) => m.id === 'TST-T003' && /needs fix X/.test(m.excerpt)),
    'send-back reaches the agent mention inbox',
  );

  // The comment event lands BEFORE the send-back status event in the markdown truth.
  const { readFileSync } = await import('node:fs');
  const raw = readFileSync(join(fixtureRoot, '.ai', 'tickets', 'TST-T003-seed.md'), 'utf8');
  assert.ok(raw.indexOf('needs fix X') < raw.lastIndexOf('(status)'), 'comment precedes the status event');
});

// ---- cross-project waiting board (survey.mjs data) ----
test('GET /api/waiting surfaces a review ticket from a central notebook', async () => {
  const r = await get('/api/waiting');
  assert.equal(r.status, 200);
  const wt = r.body.data.find((b) => b.project === 'wtproj');
  assert.ok(wt, 'wtproj on the waiting board');
  assert.ok(wt.items.some((i) => i.kind === 'review' && i.id === 'WT-T001'));
});

// ---- single-port static UI (npm start mode) ----
test('serves ui/dist from the API port with SPA fallback; /api keeps JSON 404', async () => {
  const uiDist = tmp('kit-api-ui-');
  writeFileSync(join(uiDist, 'index.html'), '<!doctype html><title>kit-ui-fixture</title>');
  const uiApp = buildApp({ ...config, uiDist });
  const uiServer = uiApp.listen(0, '127.0.0.1');
  await new Promise((r) => uiServer.once('listening', r));
  const uiBase = `http://127.0.0.1:${uiServer.address().port}`;
  try {
    const root = await fetch(uiBase + '/');
    assert.equal(root.status, 200);
    assert.match(await root.text(), /kit-ui-fixture/);
    const spa = await fetch(uiBase + '/p/TST/t/TST-T001');
    assert.equal(spa.status, 200);
    assert.match(await spa.text(), /kit-ui-fixture/, 'SPA route falls back to index.html');
    const api = await fetch(uiBase + '/api/nonexistent');
    assert.equal(api.status, 404);
    assert.match(api.headers.get('content-type'), /application\/json/, '/api 404 stays typed JSON');
  } finally {
    uiServer.close();
  }
});

test('static UI disabled cleanly when no build exists', async () => {
  const bare = buildApp({ ...config, uiDist: join(tmp('kit-api-noui-'), 'missing') });
  const bareServer = bare.listen(0, '127.0.0.1');
  await new Promise((r) => bareServer.once('listening', r));
  try {
    const res = await fetch(`http://127.0.0.1:${bareServer.address().port}/`);
    assert.equal(res.status, 404);
    assert.match(res.headers.get('content-type'), /application\/json/);
  } finally {
    bareServer.close();
  }
});

// ---- project settings: display title (KIT-T137) ----
test('GET /api/projects defaults displayName to the folder name made readable, never the id key', async () => {
  const r = await get('/api/projects');
  const tst = r.body.data.find((p) => p.key === 'TST');
  assert.equal(tst.displayName, readableName(basename(fixtureRoot)));
  assert.notEqual(tst.displayName, 'TST');
});

test('PATCH /api/projects/:key writes display_name durably and serves it on the next read', async () => {
  const res = await fetch(base + '/api/projects/TST', {
    method: 'PATCH',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ displayName: 'Test Project' }),
  });
  assert.equal(res.status, 200);
  const body = await res.json();
  assert.equal(body.data.displayName, 'Test Project');
  const { readFileSync } = await import('node:fs');
  const cfg = readFileSync(join(fixtureRoot, '.ai', 'config.yml'), 'utf8');
  assert.match(cfg, /^display_name: "Test Project"$/m, 'display_name landed in the config truth');
  const list = await get('/api/projects');
  assert.equal(list.body.data.find((p) => p.key === 'TST').displayName, 'Test Project');
});

test('PATCH /api/projects/:key rejects empty and newline display names', async () => {
  for (const displayName of ['   ', 'has\nnewline']) {
    const res = await fetch(base + '/api/projects/TST', {
      method: 'PATCH',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ displayName }),
    });
    assert.equal(res.status, 400);
  }
});

// KIT-T147 fix to KIT-T137: quotes are now ALLOWED — escaped on write, unescaped on read.
test('PATCH /api/projects/:key round-trips a display name containing a double-quote', async () => {
  const displayName = 'A "Quoted" Name';
  const res = await fetch(base + '/api/projects/TST', {
    method: 'PATCH',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ displayName }),
  });
  assert.equal(res.status, 200);
  assert.equal((await res.json()).data.displayName, displayName);
  const { readFileSync } = await import('node:fs');
  const cfg = readFileSync(join(fixtureRoot, '.ai', 'config.yml'), 'utf8');
  assert.match(cfg, /display_name: "A \\"Quoted\\" Name"/, 'quotes escaped in the config truth');
  const list = await get('/api/projects');
  assert.equal(list.body.data.find((p) => p.key === 'TST').displayName, displayName, 'reads back verbatim');
});

// ---- acceptance criteria: tick / untick / add from the browser (KIT-T153) ----
const criteriaOf = async (id) => (await get(`/api/projects/TST/tickets/${id}`)).body.data.acceptanceCriteria;

test('POST criteria/:index/tick is durable in markdown and shows on the next cache-served GET', async () => {
  const ticked = await post('/api/projects/TST/tickets/TST-T002/criteria/0/tick', {});
  assert.equal(ticked.status, 200);
  assert.equal(ticked.body.data.criterion, 'only criterion');
  assert.equal(ticked.body.data.checked, true);

  assert.deepEqual(await criteriaOf('TST-T002'), [{ index: 0, text: 'only criterion', checked: true }]);
  const { readFileSync } = await import('node:fs');
  const raw = readFileSync(join(fixtureRoot, '.ai', 'tickets', 'TST-T002-seed.md'), 'utf8');
  assert.match(raw, /- \[x\] only criterion/, 'the box is checked in the markdown truth');
  assert.match(raw, /\(comment\) ticked: only criterion/, 'the tick is stamped in History');
});

test('POST criteria/:index/untick reopens it and stamps its own History line', async () => {
  const unticked = await post('/api/projects/TST/tickets/TST-T002/criteria/0/untick', {});
  assert.equal(unticked.status, 200);
  assert.equal(unticked.body.data.checked, false);
  assert.deepEqual(await criteriaOf('TST-T002'), [{ index: 0, text: 'only criterion', checked: false }]);
  const { readFileSync } = await import('node:fs');
  const raw = readFileSync(join(fixtureRoot, '.ai', 'tickets', 'TST-T002-seed.md'), 'utf8');
  assert.match(raw, /\(comment\) unticked: only criterion/);
});

test('criteria refusals: no-op flip → 409, bad index → 400, unknown ticket → 404', async () => {
  const stale = await post('/api/projects/TST/tickets/TST-T002/criteria/0/untick', {});
  assert.equal(stale.status, 409);
  assert.equal(stale.body.error.code, 'stale_criterion');

  assert.equal((await post('/api/projects/TST/tickets/TST-T002/criteria/9/tick', {})).status, 400);
  const negative = await post('/api/projects/TST/tickets/TST-T002/criteria/-1/tick', {});
  assert.equal(negative.status, 400);
  assert.equal(negative.body.error.code, 'bad_request');
  assert.equal((await post('/api/projects/TST/tickets/TST-T999/criteria/0/tick', {})).status, 404);
});

test('POST criteria appends a criterion the detail payload then addresses by index', async () => {
  const added = await post('/api/projects/TST/tickets/TST-T002/criteria', { text: '  added from the browser  ' });
  assert.equal(added.status, 201);
  assert.equal(added.body.data.criterion, 'added from the browser');

  assert.deepEqual(await criteriaOf('TST-T002'), [
    { index: 0, text: 'only criterion', checked: false },
    { index: 1, text: 'added from the browser', checked: false },
  ]);
  // …and that index is immediately tickable — read and write agree on which line row 1 is.
  assert.equal((await post('/api/projects/TST/tickets/TST-T002/criteria/1/tick', {})).status, 200);
  assert.equal((await criteriaOf('TST-T002'))[1].checked, true);

  assert.equal((await post('/api/projects/TST/tickets/TST-T002/criteria', { text: '   ' })).status, 400);
  assert.equal((await post('/api/projects/TST/tickets/TST-T002/criteria', { text: 'one\ntwo' })).status, 400);
});

// ---- ticket creation from the browser (KIT-T153) ----
test('POST /api/projects/:key/tickets mints the id and the new ticket reads back', async () => {
  const created = await post('/api/projects/TST/tickets', {
    type: 'feature', title: 'Made from the browser', priority: 'high', description: 'why it matters',
  });
  assert.equal(created.status, 201);
  assert.equal(created.body.data.id, 'TST-T004', 'id minted as max+1, never client-supplied');
  assert.match(created.body.data.file, /^\.ai\/tickets\/TST-T004-/);

  const detail = await get('/api/projects/TST/tickets/TST-T004');
  assert.equal(detail.status, 200);
  assert.equal(detail.body.data.status, 'todo');
  assert.equal(detail.body.data.priority, 'high');
  assert.match(detail.body.data.description, /why it matters/);
});

test('create refusals: missing type/title, unknown type, unknown priority → 400', async () => {
  assert.equal((await post('/api/projects/TST/tickets', { title: 'no type' })).status, 400);
  assert.equal((await post('/api/projects/TST/tickets', { type: 'feature', title: '  ' })).status, 400);
  assert.equal((await post('/api/projects/TST/tickets', { type: 'wat', title: 'bad type' })).status, 400);
  assert.equal(
    (await post('/api/projects/TST/tickets', { type: 'feature', title: 'bad priority', priority: 'urgent' })).status,
    400,
  );
});

test('a project with no local repo refuses every write with 409 not_writable', async () => {
  const central = buildApp({
    ...config,
    discovery: createStaticDiscovery([{ key: 'RO', name: 'central-only', root: null, aiDir: tmp('kit-api-ro-') }]),
  });
  const roServer = central.listen(0, '127.0.0.1');
  await new Promise((r) => roServer.once('listening', r));
  const roBase = `http://127.0.0.1:${roServer.address().port}`;
  const roPost = async (path, payload) => {
    const res = await fetch(roBase + path, {
      method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(payload),
    });
    return { status: res.status, body: await res.json() };
  };
  try {
    for (const [path, payload] of [
      ['/api/projects/RO/tickets', { type: 'feature', title: 'nope' }],
      ['/api/projects/RO/tickets/RO-T001/criteria', { text: 'nope' }],
      ['/api/projects/RO/tickets/RO-T001/criteria/0/tick', {}],
    ]) {
      const r = await roPost(path, payload);
      assert.equal(r.status, 409, `${path} → 409`);
      assert.equal(r.body.error.code, 'not_writable');
    }
  } finally {
    roServer.close();
  }
});
