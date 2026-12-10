// errors.test.mjs — the central error handler answers a client fault with its own 4xx and keeps 500 for a real server fault.
// A malformed percent escape in a path (Express raises a URIError carrying status 400) is a client fault.
// Run: node --test server/errors.test.mjs

import { test, before, after } from 'node:test';
import assert from 'node:assert/strict';
import http from 'node:http';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import express from 'express';

const CALL_LIMIT_MS = 8000;
const base = mkdtempSync(join(tmpdir(), 'kit-err-'));
process.env.CLAUDE_PLUGIN_ROOT = join(base, 'plugin');
process.env.CLAUDE_HOME = join(base, 'home');
process.env.KIT_API_AUTOCOMMIT = '0';

const { buildApp } = await import('./app.mjs');
const { resolveConfig } = await import('./config.mjs');
const { createStaticDiscovery } = await import('./services/discovery.mjs');
const { errorHandler } = await import('./lib/errors.mjs');

const ui = join(base, 'ui');
const webDir = join(base, 'web');
mkdirSync(ui);
mkdirSync(webDir);
writeFileSync(join(ui, 'index.html'), '<!doctype html><div id="root"></div>');

let server;
let port;
let faulty;
let faultyPort;
before(async () => {
  const config = resolveConfig({ discovery: createStaticDiscovery([]), dbPath: join(base, 'cache.db'), uiDist: ui, webDir, corsOrigin: undefined });
  server = http.createServer(buildApp(config));
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  port = server.address().port;

  const app = express();
  app.get('/boom', () => { throw new Error('secret internal detail'); });
  app.use(errorHandler);
  faulty = http.createServer(app);
  await new Promise((resolve) => faulty.listen(0, '127.0.0.1', resolve));
  faultyPort = faulty.address().port;
});
after(() => {
  for (const s of [server, faulty]) {
    s.closeAllConnections();
    s.close();
  }
  rmSync(base, { recursive: true, force: true });
});

function get(targetPort, path) {
  return new Promise((resolve, reject) => {
    const req = http.request({ host: '127.0.0.1', port: targetPort, method: 'GET', path, agent: false, timeout: CALL_LIMIT_MS, headers: { Host: `127.0.0.1:${targetPort}` } }, (res) => {
      let text = '';
      res.on('data', (c) => { text += c; });
      res.on('end', () => resolve({ status: res.statusCode, text, headers: res.headers }));
    });
    req.on('timeout', () => req.destroy(new Error(`no answer to GET ${path}`)));
    req.on('error', reject);
    req.end();
  });
}

for (const path of ['/p/%E0%A4%A', '/api/projects/%E0%A4%A/tickets']) {
  test(`a malformed percent escape answers 400 with a typed body: ${path}`, async () => {
    const r = await get(port, path);
    assert.equal(r.status, 400, r.text);
    assert.match(r.headers['content-type'], /application\/json/);
    const body = JSON.parse(r.text);
    assert.equal(body.error.code, 'bad_request');
    assert.equal(typeof body.error.message, 'string');
    assert.doesNotMatch(r.text, /URIError|decodeURIComponent|\.mjs|\bat /, 'no stack or internals leak');
  });
}

test('a plain Error thrown inside a route still answers 500 without its detail', async () => {
  const r = await get(faultyPort, '/boom');
  assert.equal(r.status, 500);
  const body = JSON.parse(r.text);
  assert.equal(body.error.code, 'internal_error');
  assert.doesNotMatch(r.text, /secret internal detail/);
});
