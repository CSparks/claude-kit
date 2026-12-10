// request-guard — the web UI answers only requests that are plainly its own. It is always up and writes to the maintainer's
// tickets, and any page open in a browser on this machine can send it requests (KIT-T291 review).
//
//   hostGuard()              -> refuses a Host that is not 127.0.0.1:<port> or localhost:<port> (DNS rebinding), on every route
//   tokenGuard(token)        -> the backend process refuses any request that does not carry its parent's token
//   writeGuard({ origin? })  -> refuses a write (any method but GET or HEAD) from another site or that is not JSON
//   fromOtherSite(req)       -> true for a request the browser marks cross-site or same-site
// `origin` is the page origin (or a list) of the Vite page server that proxies /api here (config.corsOrigin); no other site writes.

import { STATUS } from './status.mjs';

export const TOKEN_HEADER = 'x-kit-backend';
const READ_METHODS = new Set(['GET', 'HEAD']);
const OTHER_SITE = new Set(['cross-site', 'same-site']);
const JSON_TYPE = /^application\/json\s*(?:;|$)/i;
const HOSTS = ['127.0.0.1', 'localhost'];

const refuse = (res, status, code, message) => res.status(status).json({ error: { code, message } });

export const fromOtherSite = (req) => OTHER_SITE.has(String(req.headers['sec-fetch-site'] || '').toLowerCase());

const ownOrigins = (port, extra) => [...HOSTS.map((h) => `http://${h}:${port}`), ...extra];

export function hostGuard() {
  return (req, res, next) => {
    const port = req.socket.localPort;
    const host = String(req.headers.host || '').toLowerCase();
    if (HOSTS.some((h) => host === `${h}:${port}`)) return next();
    return refuse(res, STATUS.FORBIDDEN, 'bad_host', 'this server answers only 127.0.0.1 and localhost');
  };
}

/** The backend process answers only its parent, which holds the token. */
export function tokenGuard(token) {
  return (req, res, next) => {
    if (token && req.headers[TOKEN_HEADER] === token) return next();
    return refuse(res, STATUS.FORBIDDEN, 'bad_token', 'this part of the server answers only the web UI itself');
  };
}

export function writeGuard({ origin } = {}) {
  const pageOrigins = [origin ?? []].flat();
  return (req, res, next) => {
    if (READ_METHODS.has(req.method)) return next();
    if (fromOtherSite(req) && !pageOrigins.includes(req.headers.origin)) return refuse(res, STATUS.FORBIDDEN, 'bad_origin', 'a write must come from this server\'s own page');
    const sent = req.headers.origin;
    if (sent !== undefined && !ownOrigins(req.socket.localPort, pageOrigins).includes(sent)) return refuse(res, STATUS.FORBIDDEN, 'bad_origin', 'a write must come from this server\'s own page');
    if (!JSON_TYPE.test(String(req.headers['content-type'] || ''))) return refuse(res, STATUS.UNSUPPORTED_MEDIA, 'json_required', 'a write must be sent as application/json');
    return next();
  };
}
