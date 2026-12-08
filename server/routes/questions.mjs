// The /api/questions surface (KIT-D185): the questions Chris asks and their answers, across every project. Reads come from the
// asked store; the one write is the seen mark, a POST (a GET never changes anything). /stream is a server-sent event feed of
// the counts, so an open page updates when any session records a question or an answer.

import { Router } from 'express';
import { askedDir, questionCounts } from '../../hooks/lib/asked-store.mjs';
import { touchActive } from '../../hooks/lib/web-ui.mjs';
import { asyncHandler, send } from '../lib/respond.mjs';
import { createLabeler } from '../lib/project-labels.mjs';
import { createFeed } from '../services/questions-feed.mjs';
import { markViewed, questionsView } from '../services/questions.mjs';

const KEEPALIVE_MS = 25 * 1000;

export function questionsRoutes(config) {
  const router = Router();
  const dir = config.askedDir || askedDir();
  const feed = createFeed(dir, { pollMs: config.feedPollMs });
  const labelOf = createLabeler(config);

  router.get('/', asyncHandler(async (req, res) => {
    const { project, status, q, page, pageSize } = req.query;
    const data = questionsView(dir, { project: project ? String(project) : '', status: status ? String(status) : '', q: q ? String(q) : '', page, pageSize }, labelOf);
    send(res, data, { count: data.records.length });
  }));

  router.get('/counts', (req, res) => send(res, questionCounts(dir)));

  router.post('/seen', asyncHandler(async (req, res) => {
    send(res, markViewed(dir, (req.body || {}).upTo), { written: true });
  }));

  router.get('/stream', (req, res) => {
    res.set({ 'Content-Type': 'text/event-stream', 'Cache-Control': 'no-cache', Connection: 'keep-alive' });
    res.flushHeaders();
    const push = (counts) => res.write(`event: counts\ndata: ${JSON.stringify(counts)}\n\n`);
    push(questionCounts(dir));
    const off = feed.subscribe(push);
    const keepalive = setInterval(() => {
      res.write(': keepalive\n\n');
      if (config.webDir) { try { touchActive(config.webDir); } catch { /* advisory */ } }
    }, KEEPALIVE_MS);
    req.on('close', () => { clearInterval(keepalive); off(); });
  });

  return router;
}
