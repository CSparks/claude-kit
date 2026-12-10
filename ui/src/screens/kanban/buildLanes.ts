// The board's lanes for the current filters: each lane's cards in order (priority then id; Done newest close first) and the
// count shown on its head and button. A card sits in the lane `laneOf` names, so a card being moved shows in its target lane.

import { DONE_STATUS, LANES, matchesFind, sortCards, sortDone, type Lane } from '../../lib/lanes';
import type { TicketListItem } from '../../types';

export interface BoardLane {
  lane: Lane;
  tickets: TicketListItem[];
}

interface Options {
  tickets: TicketListItem[];
  priorities: string[];
  laneOf(ticket: TicketListItem): string;
  type: string;
  find: string;
}

export function buildLanes({ tickets, priorities, laneOf, type, find }: Options): BoardLane[] {
  const needle = find.trim();
  const shown = tickets.filter((t) => (type === 'all' || t.type === type) && (needle === '' || matchesFind(t, needle)));
  return LANES.map((lane) => {
    const inLane = shown.filter((t) => laneOf(t) === lane.status);
    return { lane, tickets: lane.status === DONE_STATUS ? sortDone(inLane) : sortCards(inLane, priorities) };
  });
}
