// The front server's routes for everything that reads the project stores: each is answered from the backend pool's saved
// answer at once (refreshed behind it), so a slow store never holds up a page. Reads carry `meta.cachedAt` and `meta.stale`;
// a first read that takes longer than the pool's wait answers 503 `warming`, which the page retries by itself. Health is the
// saved answer too, never a wait.

import { Router } from 'express';
import { Warming } from '../lib/backend-pool.mjs';
import { STATUS } from '../lib/status.mjs';
import { send } from '../lib/respond.mjs';

const WARM_PATHS = ['/api/projects', '/api/waiting', '/api/mentions', '/health'];
const RETRY_AFTER_S = 2;

function withProvenance(answer) {
  let json;
  try { json = JSON.parse(answer.body); } catch { return answer.body; }
  if (answer.status !== STATUS.OK || !json || typeof json !== 'object' || !('data' in json)) return answer.body;
  return JSON.stringify({ ...json, meta: { ...json.meta, cachedAt: answer.cachedAt, stale: !!answer.stale } });
}

const reply = (res, answer) => res.status(answer.status).type('application/json').send(withProvenance(answer));

export function backendProxy(backend) {
  const router = Router();
  router.use(async (req, res) => {
    try {
      const answer = req.method === 'GET' || req.method === 'HEAD'
        ? await backend.get(req.originalUrl)
        : await backend.write(req.method, req.originalUrl, req.body);
      reply(res, answer);
    } catch (error) {
      const warming = error instanceof Warming;
      res.set('Retry-After', String(RETRY_AFTER_S)).status(STATUS.UNAVAILABLE).json({ error: { code: warming ? 'warming' : 'backend_down', message: warming ? 'The project stores are still being read; trying again.' : 'The part of the server that reads the project stores is not answering; trying again.' } });
    }
  });
  return router;
}

export function healthFromBackend(backend) {
  const router = Router();
  router.get('/', (req, res) => {
    backend.refresh('/health');
    const saved = backend.peek('/health');
    let cacheFresh = null;
    try { cacheFresh = JSON.parse(saved?.body ?? '{}').data?.cacheFresh ?? null; } catch { /* no saved answer yet */ }
    send(res, { status: 'ok', cacheFresh });
  });
  return router;
}

export const warmPaths = () => WARM_PATHS;
