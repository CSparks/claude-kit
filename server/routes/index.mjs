// Mount every route group onto the app, then the 404 + central error handler LAST (so an
// unmatched path and any thrown ApiError both get the typed-JSON treatment). config.role picks the part:
// 'front' answers the browser (the questions, identity and static page here; the project-store routes through the backend
// pool), 'backend' serves only the project-store routes, and no role mounts everything in one process.

import { backendProxy, healthFromBackend } from './backend-proxy.mjs';
import { healthRoutes } from './health.mjs';
import { meRoutes } from './me.mjs';
import { mentionsRoutes } from './mentions.mjs';
import { projectRoutes } from './projects.mjs';
import { questionsRoutes } from './questions.mjs';
import { residentRoutes } from './resident.mjs';
import { waitingRoutes } from './waiting.mjs';
import { staticUiRoutes } from '../lib/static-ui.mjs';
import { stall } from '../lib/stall.mjs';
import { notFoundHandler, errorHandler } from '../lib/errors.mjs';

const STORE_PREFIXES = ['/api/mentions', '/api/projects', '/api/waiting'];

function mountFront(app, config) {
  app.use('/health', healthFromBackend(config.backend));
  app.use('/api/resident', residentRoutes(config.identity || {}));
  app.use('/api/questions', questionsRoutes(config));
  app.use('/api/me', meRoutes());
  for (const prefix of STORE_PREFIXES) app.use(prefix, backendProxy(config.backend));
}

function mountStoreRoutes(app, config) {
  if (config.stallMs) app.use(STORE_PREFIXES, stall(config.stallMs));
  app.use('/health', healthRoutes(config));
  app.use('/api/mentions', mentionsRoutes(config));
  app.use('/api/projects', projectRoutes(config));
  app.use('/api/waiting', waitingRoutes());
}

export function mountRoutes(app, config) {
  if (config.role === 'front') mountFront(app, config);
  else {
    if (config.role !== 'backend') {
      app.use('/api/resident', residentRoutes(config.identity || {}));
      app.use('/api/questions', questionsRoutes(config));
    }
    app.use('/api/me', meRoutes());
    mountStoreRoutes(app, config);
  }
  if (config.role !== 'backend') {
    const ui = staticUiRoutes(config.uiDist);
    if (ui) app.use(ui);
  }
  app.use(notFoundHandler);
  app.use(errorHandler);
  return app;
}
