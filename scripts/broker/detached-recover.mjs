// detached-recover.mjs — the stale-link recovery of link-recover.mjs (KIT-T500) for a `builds --run` command (KIT-T1283),
// which runs in its own worker and not through the daemon's runCancellable.
//
//   recoverStaleLink({ log, cwd, root?, env?, isAborted?, probe?, sleep?, waitMs?, pollMs? })
//       -> null                    the log shows no stale link failure (or the run was stopped while it waited)
//       -> { retry: true, note }   the failing crate's incremental units are cleared: run the command once more
//       -> { note }                nothing cleared and no retry (the target folder is unknown, or another build still holds it)
//   busyHolds(targetDir, holds)    -> descriptions of the live build holds whose directory shares the target's checkout
//
// Units are cleared only once no other build holds the target's checkout: a hold is a cargo build that took cores from the machine
// budget (build-slot-store.mjs; the shims, the daemon and `builds --run` all take one). The wait is bounded by `waitMs` and the
// caller's time limit, which the retry also runs inside.

import { resolve, sep } from 'node:path';
import { liveHolds } from './build-slot-store.mjs';
import { describeUnreadable } from './half-written.mjs';
import { linkFailure, recoverLink, targetDirOf } from './link-recover.mjs';

export const RECOVER_WAIT_MS = 60000;
const POLL_MS = 2000;
const sleepAsync = (ms) => new Promise((done) => setTimeout(done, ms));

const norm = (p) => resolve(p).toLowerCase().replace(/[\\/]+$/, '');
const within = (inner, outer) => inner === outer || inner.startsWith(outer + sep.toLowerCase()) || inner.startsWith(`${outer}/`);

export function busyHolds(targetDir, holds = liveHolds()) {
  const checkout = norm(resolve(targetDir, '..'));
  return holds
    .filter((h) => h.unreadable || (h.cwd && (within(norm(h.cwd), checkout) || within(checkout, norm(h.cwd)))))
    .map((h) => (h.unreadable ? describeUnreadable(h) : `pid ${h.pid} ${h.label || 'a cargo build'}`));
}

export async function recoverStaleLink({ log, cwd, root = cwd, env = process.env, isAborted = () => false, probe, sleep = sleepAsync, waitMs = RECOVER_WAIT_MS, pollMs = POLL_MS }) {
  const failure = linkFailure(log);
  if (!failure) return null;
  const targetDir = targetDirOf(log, { cwd, root, env });
  if (!targetDir) return { note: 'link failure (undefined anon.*.llvm symbol): the target folder is not known, so nothing was cleared and the command was not retried' };
  const busyNow = probe || (() => busyHolds(targetDir));
  const started = Date.now();
  let busy = busyNow();
  while (busy.length && !isAborted() && Date.now() - started < waitMs) {
    await sleep(pollMs);
    busy = busyNow();
  }
  if (isAborted()) return null;
  if (busy.length) return { note: `link failure (undefined anon.*.llvm symbol): not cleared, ${busy.length} other build(s) hold ${targetDir} (${busy[0]}); not retried` };
  return { retry: true, note: recoverLink(targetDir, failure) };
}
