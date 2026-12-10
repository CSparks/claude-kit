// security.test.mjs — the always-on web UI is reachable from every page open in a browser on this machine, so it answers only
// requests that are plainly its own (KIT-T291 review): Host is 127.0.0.1:<port> or localhost:<port> (DNS rebinding), a write
// comes from the server's own origin as JSON (cross-site forms), and a GET changes nothing. Run: node --test server/security.test.mjs

import { test, before, after } from 'node:test';
import assert from 'node:assert/strict';
import http from 'node:http';
import { existsSync, mkdirSync, mkdtempSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const CALL_LIMIT_MS = 8000;
const ACTIVE_WINDOW_MS = 5200;
const base = mkdtempSync(join(tmpdir(), 'kit-sec-'));
process.env.CLAUDE_PLUGIN_ROOT = join(base, 'plugin');
process.env.CLAUDE_HOME = join(base, 'home');
process.env.KIT_API_AUTOCOMMIT = '0';

const { buildApp } = await import('./app.mjs');
const { resolveConfig } = await import('./config.mjs');
const { createStaticDiscovery } = await import('./services/discovery.mjs');

const ui = join(base, 'ui');
const webDir = join(base, 'web');
mkdirSync(ui);
mkdirSync(webDir);
writeFileSync(join(ui, 'index.html'), '<!doctype html><div id="root"></div>');

let server;
let port;
before(async () => {
  const config = resolveConfig({ discovery: createStaticDiscovery([]), dbPath: join(base, 'cache.db'), uiDist: ui, webDir, corsOrigin: undefined });
  server = http.createServer(buildApp(config));
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  port = server.address().port;
});
after(() => {
  server.closeAllConnections();
  server.close();
  rmSync(base, { recursive: true, force: true });
});

function call(method, path, { headers = {}, body } = {}) {
  return new Promise((resolve, reject) => {
    const req = http.request({ host: '127.0.0.1', port, method, path, agent: false, timeout: CALL_LIMIT_MS, headers: { Host: `127.0.0.1:${port}`, ...headers } }, (res) => {
      let text = '';
      res.on('data', (c) => { text += c; });
      res.on('end', () => resolve({ status: res.statusCode, text, headers: res.headers }));
    });
    req.on('timeout', () => req.destroy(new Error(`no answer to ${method} ${path}`)));
    req.on('error', reject);
    req.end(body);
  });
}
const json = { 'Content-Type': 'application/json' };
const own = () => `http://127.0.0.1:${port}`;
const stampTime = () => (existsSync(join(webDir, 'active')) ? statSync(join(webDir, 'active')).mtimeMs : 0);

test('a Host that is not this server is refused on every kind of route', async () => {
  for (const host of ['evil.example', `evil.example:${port}`, `127.0.0.1.evil.example:${port}`, `127.0.0.1:${port + 1}`, 'localhost']) {
    for (const path of ['/', '/api/resident', '/health', '/api/me', '/assets/x.js']) {
      const r = await call('GET', path, { headers: { Host: host } });
      assert.equal(r.status, 403, `${host} ${path}`);
      assert.doesNotMatch(r.text, /evil\.example/, 'the foreign name is not echoed');
    }
  }
  for (const host of [`127.0.0.1:${port}`, `localhost:${port}`, `LOCALHOST:${port}`]) {
    assert.equal((await call('GET', '/api/resident', { headers: { Host: host } })).status, 200, host);
  }
});

test('a write from another site is refused: foreign Origin, cross-site or same-site fetch metadata', async () => {
  for (const headers of [{ Origin: 'http://evil.example' }, { Origin: `http://127.0.0.1:${port + 1}` }, { Origin: 'null' }, { 'Sec-Fetch-Site': 'cross-site' }, { 'Sec-Fetch-Site': 'same-site' }]) {
    const r = await call('POST', '/api/mentions/ack-all', { headers: { ...json, ...headers }, body: '{}' });
    assert.equal(r.status, 403, JSON.stringify(headers));
  }
  for (const headers of [{}, { Origin: own() }, { Origin: `http://localhost:${port}` }, { 'Sec-Fetch-Site': 'same-origin' }, { 'Sec-Fetch-Site': 'none' }]) {
    const r = await call('POST', '/api/mentions/ack-all', { headers: { ...json, ...headers }, body: '{}' });
    assert.notEqual(r.status, 403, JSON.stringify(headers));
    assert.notEqual(r.status, 415, JSON.stringify(headers));
  }
});

test('with the default config the Vite page server may write through its proxy, and no other origin on its port or elsewhere may', async () => {
  const pageServer = http.createServer(buildApp(resolveConfig({ discovery: createStaticDiscovery([]), dbPath: join(base, 'cache.db'), uiDist: ui, webDir })));
  await new Promise((resolve) => pageServer.listen(0, '127.0.0.1', resolve));
  const pagePort = pageServer.address().port;
  const write = (headers) => new Promise((resolve, reject) => {
    const req = http.request({ host: '127.0.0.1', port: pagePort, method: 'POST', path: '/api/mentions/ack-all', agent: false, headers: { Host: `127.0.0.1:${pagePort}`, ...json, ...headers } }, (res) => { res.resume(); res.on('end', () => resolve(res.statusCode)); });
    req.on('error', reject);
    req.end('{}');
  });
  try {
    for (const origin of ['http://127.0.0.1:5173', 'http://localhost:5173']) assert.equal(await write({ Origin: origin, 'Sec-Fetch-Site': 'same-origin' }), 200, origin);
    for (const origin of ['http://127.0.0.1:5174', 'http://localhost:3000', 'http://evil.example']) assert.equal(await write({ Origin: origin, 'Sec-Fetch-Site': 'same-origin' }), 403, origin);
  } finally { pageServer.closeAllConnections(); pageServer.close(); }
});

test('a write must be JSON, with a body or without: a form post is refused', async () => {
  for (const headers of [{ 'Content-Type': 'application/x-www-form-urlencoded' }, { 'Content-Type': 'text/plain' }, { 'Content-Type': 'multipart/form-data; boundary=x' }, {}]) {
    const r = await call('POST', '/api/mentions/ack-all', { headers, body: headers['Content-Type'] ? 'a=b' : undefined });
    assert.equal(r.status, 415, JSON.stringify(headers));
  }
  assert.notEqual((await call('POST', '/api/mentions/ack-all', { headers: { 'Content-Type': 'application/json; charset=utf-8' }, body: '{}' })).status, 415);
});

test('a GET changes nothing: a request from another site leaves the activity stamp alone, an own one marks it', async () => {
  assert.equal((await call('GET', '/api/me')).status, 200);
  const marked = stampTime();
  assert.ok(marked > 0, 'an own request marks the machine active');
  await new Promise((resolve) => setTimeout(resolve, ACTIVE_WINDOW_MS));
  for (const path of ['/api/me', '/']) await call('GET', path, { headers: { 'Sec-Fetch-Site': 'cross-site' } });
  assert.equal(stampTime(), marked);
});

test('the page, the identity route and a JSON write from the page itself still work', async () => {
  const page = await call('GET', '/');
  assert.equal(page.status, 200);
  assert.match(page.text, /id="root"/);
  const who = JSON.parse((await call('GET', '/api/resident')).text);
  assert.equal(who.data.service, 'claude-kit-web');
  const write = await call('POST', '/api/mentions/ack-all', { headers: { ...json, Origin: own(), 'Sec-Fetch-Site': 'same-origin' }, body: '{}' });
  assert.equal(write.status, 200);
});
