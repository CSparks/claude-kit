// build-wait-reason.mjs — why a queued build waits (KIT-T1789). Pure.
//
// Builds that write into one target folder take turns, because cargo locks the folder while it compiles. A build behind such
// a lock holds no cores and holds up nobody, so it is not charged for the wait. A holder whose hold reached its test run
// (phase `running`) no longer compiles, so it no longer holds the lock. The `full` width mode (build-width.mjs) has no lock rule.
//
//   sameFolder(a, b)                      -> two target folder paths name one folder (case and slash blind)
//   lockHolder(ticket, holds, mode)       -> the hold whose folder lock `ticket` waits for, or null
//   waitReason(ticket, { holds, budget, mode }) -> text: "the folder lock held by pid 7 (label)" | "cores: wants 4, 2 free"

const slash = (p) => String(p).replace(/\\/g, '/').replace(/\/+$/, '').toLowerCase();

export const sameFolder = (a, b) => Boolean(a) && Boolean(b) && slash(a) === slash(b);

export function lockHolder(ticket, holds, mode = 'scope') {
  if (mode === 'full' || !ticket.targetDir) return null;
  return holds.find((h) => h.phase !== 'running' && sameFolder(h.targetDir, ticket.targetDir)) || null;
}

export function waitReason(ticket, { holds, budget, mode = 'scope' }) {
  const lock = lockHolder(ticket, holds, mode);
  if (lock) return `the folder lock held by pid ${lock.pid} (${lock.label})`;
  const free = Math.max(0, budget - holds.reduce((n, h) => n + (Number(h.jobs) || budget), 0));
  return `cores: wants ${ticket.jobs}, ${free} free`;
}
