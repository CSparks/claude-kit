// mentions-project.test.mjs — the mentions list and Mark all read cut to a project, through the published server entry point.
// The store: AYD (alpha-yard) holds two mentions of the maintainer and BWK (beta-works) one, posted through the comment endpoint.
// Run: node --test server/mentions-project.test.mjs

import { test, before, after } from 'node:test';
import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { startServer } from './test-server.mjs';
import { writeUiStore } from './ui-fixture.mjs';

const base = mkdtempSync(join(tmpdir(), 'kit-mp-'));
mkdirSync(join(base, 'home'), { recursive: true });
process.env.CLAUDE_HOME = join(base, 'home');
delete process.env.KIT_USER;

const PROJECTS = [
  { folder: 'alpha-yard', key: 'AYD', displayName: 'Alpha Yard', tickets: [{ status: 'doing' }] },
  { folder: 'beta-works', key: 'BWK', displayName: 'Beta Works', tickets: [{ status: 'doing' }] },
];
const MENTIONS = [['AYD', 'first alpha ping @user'], ['AYD', 'second alpha ping @user'], ['BWK', 'beta ping @user']];
const AGENT = 'user';

let server;
const get = async (path) => (await fetch(server.url(path))).json();
const post = async (path, body) => (await fetch(server.url(path), { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(body) })).json();
const summary = (data) => Object.fromEntries(data.projects.map((p) => [p.key, [p.name, p.total, p.unread]]));

before(async () => {
  server = await startServer({ base, registry: writeUiStore(base, PROJECTS) });
  for (const [key, text] of MENTIONS) await post(`/api/projects/${key}/tickets/${key}-T001/comments`, { text, author: 'claude' });
});
after(async () => {
  await server.stop();
  try { rmSync(base, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 }); } catch { /* the server's files may still be closing */ }
});

test('the list carries every project with its totals, and a project choice cuts the mentions and recounts unread', async () => {
  const all = (await get(`/api/mentions?agent=${AGENT}`)).data;
  assert.equal(all.mentions.length, 3); assert.equal(all.unreadCount, 3);
  assert.deepEqual(summary(all), { AYD: ['Alpha Yard', 2, 2], BWK: ['Beta Works', 1, 1] });

  const alpha = (await get(`/api/mentions?agent=${AGENT}&project=AYD`)).data;
  assert.deepEqual(alpha.mentions.map((m) => m.projectKey), ['AYD', 'AYD']); assert.equal(alpha.unreadCount, 2);
  assert.deepEqual(summary(alpha), summary(all), 'the project list still names every project');

  const both = (await get(`/api/mentions?agent=${AGENT}&project=BWK&project=AYD`)).data;
  assert.equal(both.mentions.length, 3);
  const none = (await get(`/api/mentions?agent=${AGENT}&project=NOPE`)).data;
  assert.deepEqual([none.mentions.length, none.unreadCount], [0, 0]);
});

test('Mark all read with a project clears that project only', async () => {
  const done = (await post('/api/mentions/ack-all', { agent: AGENT, project: 'BWK' })).data;
  assert.equal(done.acked, 1);
  const after = (await get(`/api/mentions?agent=${AGENT}`)).data;
  assert.deepEqual(summary(after), { AYD: ['Alpha Yard', 2, 2], BWK: ['Beta Works', 1, 0] });
  assert.equal(after.unreadCount, 2);

  assert.equal((await post('/api/mentions/ack-all', { agent: AGENT })).data.acked, 2, 'no project clears the rest');
  assert.equal((await get(`/api/mentions?agent=${AGENT}`)).data.unreadCount, 0);
});
