// The READ facade: composes discovery + the cache fetchers + the detail assembler into the
// DTOs the routes return. Opens the cache ONCE per request (dbOpen's staleness→rehydrate runs
// there) and shapes camelCase output. No SQL here — that is cache-read's concern.

import { resolveAgent } from '../../scripts/comments.mjs';
import { compareIds } from '../../scripts/id-utils.mjs';
import { readConfig } from '../../scripts/t.mjs';
import { remoteWebUrl } from '../../hooks/lib.mjs';
import { withCache, fetchCounts, fetchLastActivity, fetchTickets, fetchClosedTickets, fetchTicket, fetchBody, fetchStore } from './cache-read.mjs';
import { windowStart, closedAtIso } from './closed-window.mjs';
import { mayBeCut, shownTitle } from '../../scripts/ticket-title.mjs';
import { buildTicketDetail } from './ticket-detail.mjs';
import { readDisplayName } from './discovery.mjs';
import { notFound } from '../lib/errors.mjs';

const byId = (a, b) => compareIds(a.id, b.id);

const NO_COUNTS = { open: 0, review: 0 };

// A project whose store cannot be read still lists, with no counts, so one broken store never empties the list.
function countsFor(handle, key) {
  try { return fetchCounts(handle, key); } catch { return NO_COUNTS; }
}

function lastActivityFor(handle, key) {
  try { return fetchLastActivity(handle, key); } catch { return null; }
}

function taxonomy(p) {
  try {
    const cfg = readConfig(p.root || p.aiDir, p.aiDir);
    return { types: cfg.ticketTypes, priorities: cfg.priorities };
  } catch {
    return { types: [], priorities: [] };
  }
}

// Every adopted project with its open/review counts (one cache open, one count query each).
export async function projectSummaries(config) {
  const projects = config.discovery.listProjects();
  return withCache(config, (handle) =>
    projects.map((p) => {
      const { open, review } = countsFor(handle, p.key);
      // The taxonomy travels with the row so a create form offers THIS project's configured types
      // and priorities instead of a hardcoded copy that drifts from config.yml (KIT-T153).
      return {
        key: p.key,
        name: p.name,
        displayName: readDisplayName(p.aiDir, p.label),
        openCount: open,
        reviewCount: review,
        lastActivity: lastActivityFor(handle, p.key),
        ...taxonomy(p),
      };
    }));
}

const ticketListItem = (r, title) => ({
  id: r.id, type: r.type, status: r.status, priority: r.priority, title, milestone: r.milestone || null,
});

// The board's tickets, optionally one status. With `closedWithinHours`, the done tickets leave the list
// except those closed inside the window, each carrying `closedAt`; the window is read from the cache.
export async function listTickets(config, project, status, closedWithinHours = null) {
  return withCache(config, (handle) => {
    const item = (r, extra) => ({
      ...ticketListItem(r, mayBeCut(r.title) ? shownTitle(r.title, fetchBody(handle, r.fts_rowid)) : r.title),
      ...extra,
    });
    if (closedWithinHours === null) return fetchTickets(handle, project.key, status).map((r) => item(r)).sort(byId);
    const since = windowStart(new Date(), closedWithinHours);
    const open = fetchTickets(handle, project.key).filter((r) => r.status !== 'done').map((r) => item(r));
    const closed = fetchClosedTickets(handle, project.key, since).map((r) => item(r, { closedAt: closedAtIso(r.closed_at) }));
    return [...open, ...closed].filter((t) => !status || t.status === status).sort(byId);
  });
}

export async function getTicketDetail(config, project, id, agent = resolveAgent()) {
  // origin's https web base (git-normalized), so the detail's commit-sha chips can link to
  // <remote>/commit/<sha> (KIT-T148). null when the project has no local repo / no origin.
  const remoteUrl = project.root ? remoteWebUrl(project.root) : null;
  return withCache(config, (handle) => {
    const row = fetchTicket(handle, project.key, id);
    if (!row) throw notFound(`unknown ticket '${id}' in project '${project.key}'`);
    return buildTicketDetail(row, { root: project.root, agent, remoteUrl });
  });
}

const storeItem = (r) => ({ id: r.id, type: r.type, status: r.status, title: r.title });

export async function listStore(config, project, store) {
  return withCache(config, (handle) =>
    fetchStore(handle, project.key, store).map(storeItem).sort(byId));
}
