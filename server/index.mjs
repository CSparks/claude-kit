#!/usr/bin/env node
// Entry point: resolve config, build the app, bind 127.0.0.1 ONLY. Start with:
//   node server/index.mjs            (defaults to 127.0.0.1:4319)
//   KIT_SERVER_PORT=4400 node server/index.mjs
// Hooks start it (hooks/lib/web-ui.mjs) while any Claude session runs; resident.mjs ends it when none has run for a while and
// replaces it when a newer runtime is published. A second start finds the port taken and ends quietly: one server per machine.
// This process answers the browser; the slow reads of the project stores run in a child process (backend.mjs) behind a pool
// that keeps the last answers (lib/backend-pool.mjs), so the questions and the page never wait on them.
// This is the data API; the page to open is the Vite page server on 5173 (hooks/lib/vite-dev.mjs), which proxies /api here.
// ui/dist is not committed: this process builds it after it listens when it has none (lib/ui-on-demand.mjs).

import http from 'node:http';
import { basename, join } from 'node:path';
import { hasBuiltPage, webDir } from '../hooks/lib/web-ui.mjs';
import { resolveConfig } from './config.mjs';
import { buildApp } from './app.mjs';
import { createBackend } from './lib/backend-pool.mjs';
import { ROOT, startResident } from './resident.mjs';
import { uiIsBuilt } from './lib/static-ui.mjs';
import { buildUiIfMissing } from './lib/ui-on-demand.mjs';
import { warmPaths } from './routes/backend-proxy.mjs';

// The hook service of a copy with a built page serves it on this port.
if (hasBuiltPage(ROOT)) process.exit(0);

const BIND_RETRY_MS = 300;
const BIND_RETRIES = 20;

const backend = createBackend({ file: join(ROOT, 'server', 'backend.mjs'), dir: webDir() });
const config = resolveConfig({ role: 'front', backend, webDir: webDir(), identity: { root: ROOT, sha: basename(ROOT), startedAt: new Date().toISOString() } });
const server = http.createServer(buildApp(config));

function listen(retriesLeft) {
  server.once('error', (error) => {
    if (error.code !== 'EADDRINUSE') throw error;
    if (process.env.KIT_WEB_PREDECESSOR && retriesLeft > 0) setTimeout(() => listen(retriesLeft - 1), BIND_RETRY_MS);
    else process.exit(0);
  });
  server.listen(config.port, config.host, () => {
    startResident({ server, port: server.address().port, dbPath: config.dbPath });
    backend.start();
    backend.warm(warmPaths());
    const uiState = uiIsBuilt(config.uiDist) ? `built UI at http://${config.host}:${config.port}/` : 'no ui/dist build yet, building it';
    process.stdout.write(`claude-kit web UI listening on http://${config.host}:${config.port} (${uiState}; the page to open is the Vite page server on port 5173)\n`);
    buildUiIfMissing({ uiDist: config.uiDist, dir: webDir() }).catch(() => {});
  });
}

listen(BIND_RETRIES);
