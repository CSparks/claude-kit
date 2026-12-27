// build-window-gate.mjs — a queued build whose scope another writer's edit window covers is parked, not blocking.
//
// A build waits, up to START_WAIT_S, while another writer's window (write-window.mjs) covers its scope, so that writer's edit
// lands before the build holds the files. The wait is a condition of the queue loop: the build keeps polling, holds no cores,
// and every other ticket treats it like a build behind a folder lock, out of the way (build-slot.mjs).
//
//   parkedOn(ticket, now?)      -> true when a window of another writer than the ticket's covers the ticket's scope and the
//                                  ticket is not `waitedOut`: its wait reached the cap, and it stands in line (KIT-T1856)
//   startGate({ scope, writer, capMs?, now? }) -> { window() }
//     window() -> the window the build waits on, or null once none covers its scope or it has waited capMs since first parked
//                 (one cap per build, as before: a writer editing in bursts cannot park it again and again)

import { START_WAIT_MS, blockingWindows } from './write-window.mjs';

const covering = (ticket, now) => (Array.isArray(ticket.scope) ? blockingWindows({ scope: ticket.scope, writer: ticket.writer || '', now }) : []);

export const parkedOn = (ticket, now = Date.now()) => !ticket.waitedOut && covering(ticket, now).length > 0;

export function startGate({ scope, writer = '', capMs = START_WAIT_MS, now = Date.now }) {
  let since = null;
  return {
    window() {
      const [first] = covering({ scope, writer }, now());
      if (!first) return null;
      since ??= now();
      return now() - since >= capMs ? null : first;
    },
  };
}
