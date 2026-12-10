// Board lanes, their display words, and the card sort. Pure; no browser or node imports.

export const LANES = [
  { status: 'todo', label: 'To do' },
  { status: 'doing', label: 'In progress' },
  { status: 'review', label: 'Waiting on you' },
  { status: 'done', label: 'Done' },
];

export const STATUS_LABELS = Object.fromEntries(LANES.map((l) => [l.status, l.label]));

// Same rule as scripts/id-utils.mjs compareIds: the prefix lexically, the trailing number numerically.
function compareIds(a, b) {
  const pa = String(a).match(/^(.*?)(\d+)$/);
  const pb = String(b).match(/^(.*?)(\d+)$/);
  if (!pa || !pb) return String(a).localeCompare(String(b));
  return pa[1].localeCompare(pb[1]) || parseInt(pa[2], 10) - parseInt(pb[2], 10);
}

// Highest priority first by the project's configured order; an unknown priority sorts last.
export function sortCards(tickets, priorities) {
  const rank = (p) => {
    const i = priorities.indexOf(p);
    return i === -1 ? priorities.length : i;
  };
  return [...tickets].sort((a, b) => rank(a.priority) - rank(b.priority) || compareIds(a.id, b.id));
}

export function leadMarker(priority) {
  return priority === 'critical' || priority === 'high' ? priority : null;
}

export const TYPE_FILTERS = ['all', 'bug', 'feature', 'tech-debt'];
export const DONE_WINDOW_HOURS = 24;
export const MOVE_TOAST_MS = 4000;
export const DONE_EMPTY = 'Nothing closed in the last day';

export const DONE_STATUS = 'done';

// What a move needs: nothing, a refusal (Done takes and gives no cards), a reason (a backward move), or a direct move.
export function planMove(from, to) {
  const order = LANES.map((l) => l.status);
  const fromIdx = order.indexOf(from);
  const toIdx = order.indexOf(to);
  if (fromIdx === -1 || toIdx === -1 || fromIdx === toIdx) return 'none';
  if (from === DONE_STATUS || to === DONE_STATUS) return 'refused-done';
  return toIdx < fromIdx ? 'needs-reason' : 'direct';
}

// The lanes the Move menu offers: every lane but Done and the card's own; none for a Done card.
export function moveTargets(from) {
  if (from === DONE_STATUS) return [];
  return LANES.filter((l) => l.status !== DONE_STATUS && l.status !== from);
}

// Newest close first; a ticket with no close time sorts last.
export function sortDone(tickets) {
  const closed = (t) => {
    const ms = Date.parse(t.closedAt ?? '');
    return Number.isNaN(ms) ? -Infinity : ms;
  };
  return [...tickets].sort((a, b) => {
    const ca = closed(a);
    const cb = closed(b);
    return ca === cb ? compareIds(a.id, b.id) : cb - ca;
  });
}

// Case-insensitive substring test on the id or title.
export function matchesFind(ticket, needle) {
  const n = needle.toLowerCase();
  return ticket.id.toLowerCase().includes(n) || ticket.title.toLowerCase().includes(n);
}
