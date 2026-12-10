// ui-on-demand.test.mjs — ui/dist is not committed: the static router answers only once a build exists, and the resident server
// builds one when it has none, one build at a time (KIT-T1896). Run: node --test server/ui-on-demand.test.mjs

import { test, after } from 'node:test';
import assert from 'node:assert/strict';
import express from 'express';
import { existsSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { staticUiRoutes } from './lib/static-ui.mjs';
import { buildUiIfMissing } from './lib/ui-on-demand.mjs';

const base = mkdtempSync(join(tmpdir(), 'kit-ondemand-'));
after(() => rmSync(base, { recursive: true, force: true }));

function uiFolder(name, { deps = true } = {}) {
  const ui = join(base, name);
  mkdirSync(deps ? join(ui, 'node_modules', 'typescript', 'bin') : ui, { recursive: true });
  writeFileSync(join(ui, 'package.json'), '{}');
  if (deps) writeFileSync(join(ui, 'node_modules', 'typescript', 'bin', 'tsc'), '');
  return ui;
}

test('the static router answers nothing while there is no build, then serves the page the moment one appears', async () => {
  const uiDist = join(uiFolder('route'), 'dist');
  const app = express().use(staticUiRoutes(uiDist)).use((req, res) => res.status(404).send('json-404'));
  const server = app.listen(0, '127.0.0.1');
  await new Promise((resolve) => server.once('listening', resolve));
  const get = async (path) => { const r = await fetch(`http://127.0.0.1:${server.address().port}${path}`); return [r.status, await r.text()]; };
  try {
    assert.deepEqual(await get('/anything'), [404, 'json-404']);
    mkdirSync(uiDist);
    writeFileSync(join(uiDist, 'index.html'), '<div id="root"></div>');
    assert.deepEqual(await get('/anything'), [200, '<div id="root"></div>']);
    assert.deepEqual(await get('/api/x'), [404, 'json-404'], 'an API path never falls back to the page');
  } finally { server.closeAllConnections(); server.close(); }
});

test('buildUiIfMissing builds when there is no build, skips a present one or a folder without dependencies, and runs one build at a time', async () => {
  const ui = uiFolder('build');
  const uiDist = join(ui, 'dist');
  const dir = join(base, 'web');
  mkdirSync(dir);
  const builds = [];
  const build = async (folder) => { builds.push(folder); mkdirSync(uiDist, { recursive: true }); writeFileSync(join(uiDist, 'index.html'), 'x'); return 0; };
  assert.equal(await buildUiIfMissing({ uiDist: join(uiFolder('bare', { deps: false }), 'dist'), dir, build }), 'no-sources');
  const [first, second] = await Promise.all([buildUiIfMissing({ uiDist, dir, build: (f) => new Promise((resolve) => setTimeout(() => resolve(build(f)), 50)) }), buildUiIfMissing({ uiDist, dir, build })]);
  assert.deepEqual([first, second].sort(), ['built', 'busy']);
  assert.equal(builds.length, 1);
  assert.equal(existsSync(join(dir, 'ui-building.lock')), false, 'the lock is released');
  assert.equal(await buildUiIfMissing({ uiDist, dir, build }), 'present');
  rmSync(uiDist, { recursive: true });
  assert.equal(await buildUiIfMissing({ uiDist, dir, build: async () => 1 }), 'failed');
});
