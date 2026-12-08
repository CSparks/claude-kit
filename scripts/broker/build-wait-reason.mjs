// build-wait-reason.mjs — why a queued build waits (KIT-T1789). Pure.
//
// Builds that write into one target folder take turns, because cargo locks the folder while it compiles. A build behind such
// a lock holds no cores and holds up nobody, so it is not charged for the wait. A holder whose hold reached its test run
// (phase `running`) no longer compiles, so it no longer holds the lock. The `full` width mode (build-width.mjs) has no lock rule.
//
//   sameFolder(a, b)                      -> two target folder paths name one folder (case and slash blind)
//   lockHolder(ticket, holds, mode)       -> the hold whose folder lock `ticket` waits for, or null
//   behindSameFolder(queue, ticket, mode) -> an earlier ticket of `queue` (in queue order) waits for the same folder
//   waitReason(ticket, { holds, budget, mode, queue, parked }) -> text: "the folder lock held by pid 7 (label)" | "cores: wants 4, 2 free"
//     | "another writer's edit to land first" (`parked`); a want above the budget reads as the budget

const slash = (p) => String(p).replace(/\\/g, '/').replace(/\/+$/, '').toLowerCase();

export const sameFolder = (a, b) => Boolean(a) && Boolean(b) && slash(a) === slash(b);

export function lockHolder(ticket, holds, mode = 'scope') {
  if (mode === 'full' || !ticket.targetDir) return null;
  return holds.find((h) => h.phase !== 'running' && sameFolder(h.targetDir, ticket.targetDir)) || null;
}

/** True when an earlier ticket of the queue waits for the same target folder: builds of one folder start in the order they came (KIT-T1804). */
export function behindSameFolder(queue, ticket, mode = 'scope') {
  const at = queue.findIndex((t) => t.name === ticket.name);
  if (mode === 'full' || !ticket.targetDir || at < 1) return false;
  return queue.slice(0, at).some((t) => sameFolder(t.targetDir, ticket.targetDir));
}

export function waitReason(ticket, { holds, budget, mode = 'scope', queue = [], parked = false }) {
  if (parked) return "another writer's edit to land first (the start waits for it, and holds nobody up)";
  const lock = lockHolder(ticket, holds, mode);
  if (lock) return `the folder lock held by pid ${lock.pid} (${lock.label})`;
  if (behindSameFolder(queue, ticket, mode)) return 'an earlier build of the same folder, which starts first';
  const free = Math.max(0, budget - holds.reduce((n, h) => n + (Number(h.jobs) || budget), 0));
  return `cores: wants ${Math.min(Number(ticket.jobs) || budget, budget)}, ${free} free`;
}
