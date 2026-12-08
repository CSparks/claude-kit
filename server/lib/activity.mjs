// Request middleware: a request from a browser marks the machine active, so the web UI stays up while it is being read
// (resident.mjs). The identity and health probes and a request another site caused do not count; a stamp is written at most
// once per STAMP_EVERY_MS.

import { touchActive } from '../../hooks/lib/web-ui.mjs';
import { fromOtherSite } from './request-guard.mjs';

const STAMP_EVERY_MS = 5 * 1000;
const PROBES = ['/health', '/api/resident'];

export function activity(dir) {
  let last = 0;
  return (req, res, next) => {
    const now = Date.now();
    if (now - last >= STAMP_EVERY_MS && !fromOtherSite(req) && !PROBES.some((p) => req.path.startsWith(p))) {
      last = now;
      try { touchActive(dir); } catch { /* the stamp is advisory */ }
    }
    next();
  };
}
