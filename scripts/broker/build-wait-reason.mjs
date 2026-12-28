// build-wait-reason.mjs — why a queued build waits (KIT-T1789). Pure.
//
// Builds that write into one target folder take turns, because cargo locks the folder while it compiles. A build behind such
// a lock holds no cores and holds up nobody, so it is not charged for the wait. A holder whose hold reached its test run
// (phase `running`) no longer compiles, so it no longer holds the lock. The `full` width mode (build-width.mjs) has no lock rule.
//
//   sameFolder(a, b)                      -> two target folder paths name one folder (case and slash blind)
//   lockHolder(ticket, holds, mode)       -> the hold whose folder lock `ticket` waits for, or null
//   behindSameFolder(queue, ticket, mode) -> an earlier ticket of `queue` (in queue order) waits for the same folder
//   waitReason(ticket, { holds, budget, mode, queue, parked, commitFreeBytes? }) -> text: "the folder lock held by pid 7 (label)" | "cores: wants 4, 2 free"
//     | "another writer's edit to land first" (`parked`); a want above the budget reads as the budget. A build whose cores are
//     free (an elastic one needs MIN_ELASTIC_GRANT of them) is never said to wait for cores: it reads "its own start" (KIT-T1996),
//     or "memory: ..." when `commitFreeBytes` allows fewer cores than its smallest start, as grantFor holds it then (KIT-T2065)

import { MIN_ELASTIC_GRANT, memoryCores } from './build-grant.mjs';
import { JOB_MEM_GIB } from './jobs.mjs';

const GIB = 2 ** 30;

const slash = (p) => String(p).replace(/\\/g, '/').replace(/\/+$/, '').toLowerCase();

export const sameFolder = (a, b) => Boolean(a) && Boolean(b) && slash(a) === slash(b);

// The record of a shared build (rust/crates/kit-build/src/round.rs) names its folder as `folder`, taken for all but the member whose turn it is.
const folderOf = (hold, ticket) => (hold.folder && hold.turn !== ticket.name ? hold.folder : hold.targetDir);

export function lockHolder(ticket, holds, mode = 'scope') {
  if (mode === 'full' || !ticket.targetDir) return null;
  return holds.find((h) => h.phase !== 'running' && sameFolder(folderOf(h, ticket), ticket.targetDir)) || null;
}

/** True when an earlier ticket of the queue waits for the same target folder: builds of one folder start in queue order (KIT-T1804). */
export function behindSameFolder(queue, ticket, mode = 'scope') {
  const at = queue.findIndex((t) => t.name === ticket.name);
  if (mode === 'full' || !ticket.targetDir || at < 1) return false;
  return queue.slice(0, at).some((t) => sameFolder(t.targetDir, ticket.targetDir));
}

export function waitReason(ticket, { holds, budget, mode = 'scope', queue = [], parked = false, commitFreeBytes = Infinity }) {
  if (parked) return "another writer's edit to land first (the start waits for it, and holds nobody up)";
  const lock = lockHolder(ticket, holds, mode);
  if (lock) return `the folder lock held by pid ${lock.pid} (${lock.label})`;
  if (behindSameFolder(queue, ticket, mode)) return 'an earlier build of the same folder, which starts first';
  const free = Math.max(0, budget - holds.reduce((n, h) => n + (Number(h.jobs) || budget), 0));
  const want = Math.min(Number(ticket.jobs) || budget, budget);
  const need = ticket.elastic ? Math.min(want, MIN_ELASTIC_GRANT) : want;
  const memory = holds.length ? memoryCores({ held: holds, budget, commitFreeBytes }) : Infinity;
  if (need <= free && memory < need) {
    return `memory: wants ${want}, ${free} cores free, but ${Math.floor(commitFreeBytes / GIB)} GiB commit memory is free and a start on ${need} cores needs ${need * JOB_MEM_GIB} GiB (${JOB_MEM_GIB} GiB a core)`;
  }
  if (need <= free) return `its own start: wants ${want}, ${free} free, so the cores are there; an earlier build that fits, free memory or this build's next queue poll comes first`;
  return `cores: wants ${want}, ${free} free`;
}
