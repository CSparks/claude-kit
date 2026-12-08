// The web UI's backend process: the routes that read the project stores (projects, tickets, mentions, the waiting board, the
// viewer), started by the front server (index.mjs) as a child and reachable only with its token. Requests never walk the stores
// or rehydrate the cache; this process does that between requests, one pass at a time, so the answers the front keeps are
// never more than one pass old.

import http from 'node:http';
import { dbOpen } from '../scripts/q-lib.mjs';
import { buildApp } from './app.mjs';
import { resolveConfig } from './config.mjs';

const HOST = '127.0.0.1';
const REFRESH_EVERY_MS = 15 * 1000;

const config = resolveConfig({ role: 'backend', assumeFresh: true, backendToken: process.env.KIT_BACKEND_TOKEN });
let refreshing = false;

async function refreshCache() {
  if (refreshing) return;
  refreshing = true;
  try {
    const { handle } = await dbOpen(config.hydrateRoot, config.dbPath);
    handle?.close();
  } catch { /* the next pass tries again */ } finally {
    refreshing = false;
  }
}

const server = http.createServer(buildApp(config));
server.listen(0, HOST, () => {
  process.send?.({ ready: true, port: server.address().port });
  setInterval(refreshCache, REFRESH_EVERY_MS).unref();
  refreshCache();
});
process.on('disconnect', () => process.exit(0));
