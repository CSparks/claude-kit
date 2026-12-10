// buildApp(config) → a wired Express app WITHOUT listening (so tests can mount it on an
// ephemeral port and the entry point owns the 127.0.0.1 bind). The first middleware is the Host
// check, so nothing below it (static files, the event stream, health, every route) answers a
// request that is not addressed to this server; writes must come from its own page as JSON.
// CORS and writes are open to the Vite page server's origins only (config.corsOrigin); JSON bodies
// are parsed for the write endpoints. config.role picks the part this process serves: 'front'
// (what the browser talks to), 'backend' (the slow store reads, token-guarded), or all of it.

import express from 'express';
import cors from 'cors';
import { mountRoutes } from './routes/index.mjs';
import { activity } from './lib/activity.mjs';
import { hostGuard, tokenGuard, writeGuard } from './lib/request-guard.mjs';

export function buildApp(config) {
  const app = express();
  app.disable('x-powered-by');
  if (config.role === 'backend') app.use(tokenGuard(config.backendToken));
  app.use(hostGuard());
  if (config.webDir && config.role !== 'backend') app.use(activity(config.webDir));
  app.use(writeGuard({ origin: config.corsOrigin }));
  if (config.corsOrigin) app.use(cors({ origin: config.corsOrigin }));
  app.use(express.json());
  mountRoutes(app, config);
  return app;
}
