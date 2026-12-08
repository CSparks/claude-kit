#!/usr/bin/env node
// Entry point: resolve config, build the app, bind 127.0.0.1 ONLY. Start with:
//   node server/index.mjs            (defaults to 127.0.0.1:4319)
//   KIT_SERVER_PORT=4400 node server/index.mjs
// Hooks start it (hooks/lib/web-ui.mjs) while any Claude session runs; resident.mjs ends it when none has run for a while and
// replaces it when a newer runtime is published. A second start finds the port taken and ends quietly: one server per machine.
// The React/Vite client (http://localhost:5173) is the CORS-allowed origin in development.

import http from 'node:http';
import { basename } from 'node:path';
import { webDir } from '../hooks/lib/web-ui.mjs';
import { resolveConfig } from './config.mjs';
import { buildApp } from './app.mjs';
import { ROOT, startResident } from './resident.mjs';
import { staticUiRoutes } from './lib/static-ui.mjs';

const BIND_RETRY_MS = 300;
const BIND_RETRIES = 20;

const config = resolveConfig({ webDir: webDir(), identity: { root: ROOT, sha: basename(ROOT), startedAt: new Date().toISOString() } });
const server = http.createServer(buildApp(config));

function listen(retriesLeft) {
  server.once('error', (error) => {
    if (error.code !== 'EADDRINUSE') throw error;
    if (process.env.KIT_WEB_PREDECESSOR && retriesLeft > 0) setTimeout(() => listen(retriesLeft - 1), BIND_RETRY_MS);
    else process.exit(0);
  });
  server.listen(config.port, config.host, () => {
    startResident({ server, port: server.address().port });
    const uiState = staticUiRoutes(config.uiDist) ? `UI at http://${config.host}:${config.port}/` : 'no ui/dist build';
    process.stdout.write(`claude-kit web UI listening on http://${config.host}:${config.port} (${uiState})\n`);
  });
}

listen(BIND_RETRIES);
