// slot-order.mjs — the order builds take cores in (KIT-D105, KIT-T1044). Arrival order across the whole machine, with two
// amendments. Inside a checkout, a ticket marked `priority` (its daemon holds a submodule tree another lane of the same
// checkout is waiting for) goes ahead of that checkout's earlier tickets, so the tree is freed sooner; it never passes
// a ticket of another checkout, and a ticket without a `group` is never moved. Inside one target folder, a `cargo check`
// goes ahead of the queued tests (KIT-T2339): they trade places among that folder's own places, and a test that has
// waited CHECK_PASSES_MS is passed no more.
//
//   orderTickets([{ name, group?, priority?, kind?, targetDir? }], now?) -> names; `name` sorts by arrival, so the input is
//     taken in any order
//   kindOf(verdict) -> 'check' | 'test' | undefined   the kind a ticket carries, from build-classify's verdict

import { arrivalMs } from './build-backfill.mjs';
import { sameFolder } from './build-wait-reason.mjs';

export const CHECK_PASSES_MS = 15 * 60000;
const CHECK = 'check';
const TEST = 'test';

export const kindOf = (verdict) => (verdict.sub === CHECK ? CHECK : verdict.tests ? TEST : undefined);

function checksFirst(queue, now) {
  for (const check of queue.filter((t) => t.kind === CHECK && t.targetDir)) {
    const places = queue.flatMap((t, i) => (sameFolder(t.targetDir, check.targetDir) ? [i] : []));
    const line = places.map((i) => queue[i]);
    const from = line.indexOf(check);
    const to = line.findIndex((t) => t.kind === TEST && now - arrivalMs(t.name) < CHECK_PASSES_MS);
    if (to < 0 || to > from) continue;
    line.splice(from, 1);
    line.splice(to, 0, check);
    places.forEach((place, i) => { queue[place] = line[i]; });
  }
  return queue;
}

export function orderTickets(entries, now = Date.now()) {
  const queue = [...entries].sort((a, b) => (a.name < b.name ? -1 : a.name > b.name ? 1 : 0));
  for (const ticket of queue.filter((t) => t.priority && t.group)) {
    const from = queue.indexOf(ticket);
    const first = queue.findIndex((t) => t.group === ticket.group);
    if (first >= 0 && first < from) {
      queue.splice(from, 1);
      queue.splice(first, 0, ticket);
    }
  }
  return checksFirst(queue, now).map((t) => t.name);
}
