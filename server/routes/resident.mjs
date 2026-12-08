// GET /api/resident — who this server is, with no cache or store read: the check a hook, a test or Chris can make that the
// resident web UI is the one expected (KIT-D185). `root` is the runtime folder it runs from, `startedAt` when it began.

import { Router } from 'express';
import { send } from '../lib/respond.mjs';

const SERVICE = 'claude-kit-web';

export function residentRoutes(identity) {
  const router = Router();
  router.get('/', (req, res) => send(res, { service: SERVICE, pid: process.pid, ...identity }));
  return router;
}
