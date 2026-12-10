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
