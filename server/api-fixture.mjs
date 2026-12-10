// api-fixture — an in-process API server over a throwaway project store, for route tests.
//
//   await startApiFixture({ key, tickets })
//     -> { config, root, get(path), post(path, body), stop() }
//   tickets: [{ file, text }]; `file` is relative to `<root>/.ai/tickets` (e.g. 'archive/CLS-T002-x.md').
// The cache and registry are redirected under temp folders before the server modules load, so the
// real registry and cache are never touched. The project is registered, as dbOpen serves registered stores only.

import { mkdtempSync, mkdirSync, writeFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';

const configYml = (key) => `statuses:
  flow: [todo, doing, review, done]
  human_only: [done]
  off_board: [superseded]
uat:
  default: required
history:
  archive_done_to: tickets/archive
  events: [created, status, comment, decision, blocker, unblocked, fixed, regressed]
ids:
  key: "${key}"
  prefix: "${key}-T"
  pad: 3
`;

export async function startApiFixture({ key, tickets }) {
  const cleanups = [];
  const tmp = (prefix) => { const d = mkdtempSync(join(tmpdir(), prefix)); cleanups.push(d); return d; };
  const pluginRoot = tmp('kit-fx-plugin-');
  process.env.CLAUDE_PLUGIN_ROOT = pluginRoot;
  process.env.KIT_API_AUTOCOMMIT = '0';

  const root = tmp('kit-fx-repo-');
  const ai = join(root, '.ai');
  mkdirSync(join(ai, 'tickets', 'archive'), { recursive: true });
  writeFileSync(join(ai, 'config.yml'), configYml(key));
  for (const { file, text } of tickets) {
    mkdirSync(dirname(join(ai, 'tickets', file)), { recursive: true });
    writeFileSync(join(ai, 'tickets', file), text);
  }
  const registry = join(tmp('kit-fx-reg-'), 'registry.json');
  writeFileSync(registry, JSON.stringify({ dataRoot: tmp('kit-fx-data-'), projects: { 'fixture-proj': root } }));
  process.env.CLAUDE_KIT_REGISTRY = registry;

  const { defaultDbPath } = await import('../scripts/hydrate-db.mjs');
  const { buildApp } = await import('./app.mjs');
  const { createStaticDiscovery } = await import('./services/discovery.mjs');
  const config = {
    host: '127.0.0.1', port: 0, corsOrigin: 'http://localhost:5173', dbPath: defaultDbPath(), hydrateRoot: root,
    discovery: createStaticDiscovery([{ key, name: 'fixture-proj', root, aiDir: ai }]),
  };
  const server = buildApp(config).listen(0, '127.0.0.1');
  await new Promise((resolve) => server.once('listening', resolve));
  const base = `http://127.0.0.1:${server.address().port}`;

  const send = async (path, init) => {
    const res = await fetch(base + path, init);
    return { status: res.status, body: await res.json() };
  };
  return {
    config,
    root,
    get: (path) => send(path),
    post: (path, payload) => send(path, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(payload) }),
    stop: () => {
      server.close();
      for (const d of cleanups) { try { rmSync(d, { recursive: true, force: true }); } catch { /* best-effort */ } }
    },
  };
}
