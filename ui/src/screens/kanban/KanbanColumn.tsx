// One lane of the board: its head (name and count) over its cards. On wide screens it is a drop target; on narrow screens only
// the lane picked by the lane buttons shows. `movable: false` makes the lane a plain list (no drag, no drops, no Move).
// `doneEmpty` is the words for an empty Done lane; the default names the last-day window the project board loads.

import { DONE_EMPTY, DONE_STATUS, type Lane } from '../../lib/lanes';
import type { TicketListItem } from '../../types';
import { KanbanCard } from './KanbanCard';
import type { LaneDrop } from './useLaneDrop';
import './Kanban.css';

const NO_TICKETS = 'No tickets';

interface Props {
  lane: Lane;
  tickets: TicketListItem[];
  projectKey: string;
  movable: boolean;
  shown: boolean;
  doneEmpty?: string;
  drop?: LaneDrop;
  onMove?(ticket: TicketListItem, to: string): void;
}

export function KanbanColumn({ lane, tickets, projectKey, movable, shown, doneEmpty = DONE_EMPTY, drop, onMove }: Props) {
  const canMove = movable && lane.status !== DONE_STATUS;
  const classes = ['panel', 'kcol', shown ? 'show' : '', movable && drop?.overLane === lane.status ? 'over' : ''].filter(Boolean).join(' ');
  return (
    <section className={classes} data-st={lane.status} aria-label={lane.label} {...(movable && drop ? drop.laneProps(lane.status) : {})}>
      <header className="kh">
        <i className={`mk ${lane.status}`} />
        <h2>{lane.label}</h2>
        <span className="n">{tickets.length}</span>
      </header>
      <div className="kc">
        {tickets.length === 0 && <div className="empty">{lane.status === DONE_STATUS ? doneEmpty : NO_TICKETS}</div>}
        {tickets.map((ticket) => (
          <KanbanCard
            key={ticket.id}
            projectKey={projectKey}
            ticket={ticket}
            lane={lane.status}
            movable={canMove}
            dragging={drop?.dragId === ticket.id}
            dragProps={drop?.cardProps(ticket.id)}
            onMove={(to) => onMove?.(ticket, to)}
          />
        ))}
      </div>
    </section>
  );
}
