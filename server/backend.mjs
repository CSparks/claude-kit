// The web UI's backend process: the routes that read the project stores (projects, tickets, mentions, the waiting board, the
// viewer), started by the front server (index.mjs) as a child and reachable only with its token. Requests never walk the stores
// or rehydrate the cache; this process does that between requests, one pass at a time, so the answers the front keeps are
// never more than one pass old. Passes pause while nobody has asked for anything, and rest three times as long as the last one
// took, so a busy machine is not kept busy by the cache.

import http from 'node:http';
import { dbOpen } from '../scripts/q-lib.mjs';
import { buildApp } from './app.mjs';
import { resolveConfig } from './config.mjs';

const HOST = '127.0.0.1';
const MIN_REST_MS = 30 * 1000;
const REST_FACTOR = 3;
const IDLE_MS = 5 * 60 * 1000;

const config = resolveConfig({ role: 'backend', assumeFresh: true, backendToken: process.env.KIT_BACKEND_TOKEN });
let lastRequestAt = Date.now();

async function refreshCache() {
  const started = Date.now();
  if (started - lastRequestAt < IDLE_MS) {
    try {
      const { handle } = await dbOpen(config.hydrateRoot, config.dbPath);
      handle?.close();
    } catch { /* the next pass tries again */ }
  }
  setTimeout(refreshCache, Math.max(MIN_REST_MS, (Date.now() - started) * REST_FACTOR)).unref();
}

const app = buildApp(config);
const server = http.createServer((req, res) => {
  lastRequestAt = Date.now();
  app(req, res);
});
server.listen(0, HOST, () => {
  process.send?.({ ready: true, port: server.address().port });
  refreshCache();
});
process.on('disconnect', () => process.exit(0));
