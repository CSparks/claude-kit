// build-window-gate.mjs — a queued build that waits for another writer's edit is parked, not blocking.
//
// A build waits, up to START_WAIT_S, for another writer's edits in its scope that were under way when it asked
// (write-window.mjs), so they land before the build holds the files; an edit begun later does not hold it (KIT-D236). The wait
// is a condition of the queue loop: the build keeps polling, holds no cores, and every other ticket treats it like a build
// behind a folder lock, out of the way (build-slot.mjs). One edit goes before a build that asked first: the one of the file a
// crate is known to fail in, for a single turn (fix-turn.mjs, KIT-D238); neither the cap nor `waitedOut` shortens that turn.
//
//   parkedOn(ticket, now?)      -> true when such an edit, begun by the ticket's `ts`, covers the ticket's scope and the
//                                  ticket is not `waitedOut`: its wait reached the cap, and it stands in line (KIT-T1856)
//   startGate({ scope, writer, asked?, capMs?, now? }) -> { window() }
//     window() -> the window the build waits on, or null once none covers its scope or it has waited capMs since first parked;
//                 `asked` (ms) is when the build asked, by default now

import { fixTurnWindow } from './fix-turn.mjs';
import { START_WAIT_MS, blockingWindows } from './write-window.mjs';

const covering = ({ scope, writer, asked, now }) => (Array.isArray(scope) ? blockingWindows({ scope, writer: writer || '', asked, now }) : []);

// `yieldsToEdits` is set by the Rust runner on a queued build that stands aside for an edit (kit-build/src/edits_first.rs).
export const parkedOn = (ticket, now = Date.now()) => !!ticket.yieldsToEdits || (!ticket.waitedOut &&covering({ ...ticket, asked: Date.parse(ticket.ts), now }).length > 0)
  || !!fixTurnWindow({ scope: ticket.scope, writer: ticket.writer || '', now });

export function startGate({ scope, writer = '', capMs = START_WAIT_MS, now = Date.now, asked = now() }) {
  let since = null;
  return {
    window() {
      const fix = fixTurnWindow({ scope, writer, now: now() });
      if (fix) return fix;
      const [first] = covering({ scope, writer, asked, now: now() });
      if (!first) return null;
      since ??= now();
      return now() - since >= capMs ? null : first;
    },
  };
}
