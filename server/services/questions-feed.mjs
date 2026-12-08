// A change feed over the asked store's log: every subscriber hears the new counts when any session records a question or an
// answer, so an open page updates without a reload (KIT-T138 for this section). One stat poll runs while anyone listens.
//
//   createFeed(dir, { pollMs? }) -> { subscribe(listener) -> unsubscribe }
// The listener gets the counts (hooks/lib/asked-store.mjs questionCounts).

import { statSync } from 'node:fs';
import { join } from 'node:path';
import { questionCounts } from '../../hooks/lib/asked-store.mjs';

const POLL_MS = 1500;

function signature(dir) {
  try {
    const s = statSync(join(dir, 'events.jsonl'));
    return `${s.size}:${s.mtimeMs}`;
  } catch {
    return '';
  }
}

export function createFeed(dir, { pollMs = POLL_MS } = {}) {
  const listeners = new Set();
  let timer = null;
  let last = signature(dir);
  const poll = () => {
    const now = signature(dir);
    if (now === last) return;
    last = now;
    const counts = questionCounts(dir);
    for (const listener of listeners) listener(counts);
  };
  return {
    subscribe(listener) {
      listeners.add(listener);
      if (!timer) {
        last = signature(dir);
        timer = setInterval(poll, pollMs);
        timer.unref?.();
      }
      return () => {
        listeners.delete(listener);
        if (!listeners.size && timer) { clearInterval(timer); timer = null; }
      };
    },
  };
}
