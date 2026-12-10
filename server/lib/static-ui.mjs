// Serves the built UI (ui/dist) from the SAME port as the API: the page for a browser pointed here, and for the tests that drive the
// real entry point. The page the maintainer opens is the Vite page server (hooks/lib/vite-dev.mjs); this build is made on demand by
// lib/ui-on-demand.mjs, so the router checks for it on every request and answers nothing until it exists. Mounted BEFORE the JSON 404
// handler; /api and /health are excluded from the SPA fallback so unmatched API paths keep their typed-JSON 404.

import express, { Router } from 'express';
import { existsSync } from 'node:fs';
import { join } from 'node:path';

const API_PREFIXES = ['/api', '/health'];

export const uiIsBuilt = (uiDist) => Boolean(uiDist) && existsSync(join(uiDist, 'index.html'));

export function staticUiRoutes(uiDist) {
  if (!uiDist) return null;
  const router = Router();
  const files = express.static(uiDist);
  router.use((req, res, next) => (uiIsBuilt(uiDist) ? files(req, res, next) : next()));
  router.get('*', (req, res, next) => {
    if (!uiIsBuilt(uiDist) || API_PREFIXES.some((p) => req.path.startsWith(p))) return next();
    res.sendFile(join(uiDist, 'index.html'));
  });
  return router;
}
