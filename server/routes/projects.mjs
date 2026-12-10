// The /api/projects surface — reads served from the cache, writes routed through the t.mjs
// code paths. Thin handlers: resolve the :key to a project, call a service, envelope the
// result. All async bodies go through asyncHandler so a thrown ApiError reaches the central
// handler as its typed status.

import { Router } from 'express';
import { asyncHandler, send } from '../lib/respond.mjs';
import { STATUS } from '../lib/status.mjs';
import { resolveProject } from '../services/discovery.mjs';
import { parseWindowHours } from '../services/closed-window.mjs';
import { projectSummaries, listTickets, getTicketDetail, listStore } from '../services/projects.mjs';
import {
  postComment, setTicketStatus, setProjectDisplayName,
  setTicketCriterion, addTicketCriterion, createTicket,
} from '../services/writes.mjs';

export function projectRoutes(config) {
  const router = Router();
  const project = (req) => resolveProject(config.discovery, req.params.key);

  router.get('/', asyncHandler(async (req, res) => {
    const data = await projectSummaries(config);
    send(res, data, { count: data.length });
  }));

  router.get('/:key/tickets', asyncHandler(async (req, res) => {
    const closedWithinHours = parseWindowHours(req.query.closedWithinHours);
    const data = await listTickets(config, project(req), req.query.status, closedWithinHours);
    send(res, data, { count: data.length, status: req.query.status || null, closedWithinHours });
  }));

  router.get('/:key/tickets/:id', asyncHandler(async (req, res) => {
    const agent = req.query.agent ? String(req.query.agent) : undefined;
    const data = await getTicketDetail(config, project(req), req.params.id, agent);
    send(res, data, { cached: true });
  }));

  for (const store of ['questions', 'decisions', 'inbox', 'notes']) {
    router.get(`/:key/${store}`, asyncHandler(async (req, res) => {
      const data = await listStore(config, project(req), store);
      send(res, data, { count: data.length, store });
    }));
  }

  router.patch('/:key', asyncHandler(async (req, res) => {
    const { displayName } = req.body || {};
    const data = await setProjectDisplayName(project(req), displayName);
    send(res, data, { written: true });
  }));

  router.post('/:key/tickets/:id/comments', asyncHandler(async (req, res) => {
    const { text, author } = req.body || {};
    const data = await postComment(config, project(req), req.params.id, { text, author });
    send(res, data, { written: true }, STATUS.CREATED);
  }));

  router.post('/:key/tickets/:id/status', asyncHandler(async (req, res) => {
    const { status, agent, comment } = req.body || {};
    const data = await setTicketStatus(config, project(req), req.params.id, { status, agent, comment });
    send(res, data, { written: true });
  }));

  router.post('/:key/tickets', asyncHandler(async (req, res) => {
    const { type, title, priority, description } = req.body || {};
    const data = await createTicket(config, project(req), { type, title, priority, description });
    send(res, data, { written: true }, STATUS.CREATED);
  }));

  router.post('/:key/tickets/:id/criteria', asyncHandler(async (req, res) => {
    const { text } = req.body || {};
    const data = await addTicketCriterion(config, project(req), req.params.id, { text });
    send(res, data, { written: true }, STATUS.CREATED);
  }));

  // Two verbs rather than a PATCH body: the act is in the URL, so a tick and an untick are
  // distinct, individually auditable requests.
  for (const [act, checked] of [['tick', true], ['untick', false]]) {
    router.post(`/:key/tickets/:id/criteria/:index/${act}`, asyncHandler(async (req, res) => {
      const { note } = req.body || {};
      const data = await setTicketCriterion(config, project(req), req.params.id, {
        index: req.params.index, checked, note,
      });
      send(res, data, { written: true });
    }));
  }

  return router;
}
