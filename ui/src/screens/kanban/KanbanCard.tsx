// One ticket card. A movable card drags (native drag) and carries a Move button that opens the lane list; a card with
// `movable: false` (Done, or the all-boards view) does neither. Critical and high tickets show a priority edge, the type is a
// neutral chip, and a closed ticket shows how long ago it closed.

import { useState } from 'react';
import { Link } from 'react-router-dom';
import { TypeBadge } from '../../components/Badge';
import { leadMarker } from '../../lib/lanes';
import { relativeTime } from '../../lib/time';
import type { TicketListItem } from '../../types';
import { MoveMenu } from './MoveMenu';
import type { CardDragProps } from './useLaneDrop';

interface Props {
  projectKey: string;
  ticket: TicketListItem;
  lane: string;
  movable?: boolean;
  dragging?: boolean;
  dragProps?: CardDragProps;
  onMove?(to: string): void;
}

export function KanbanCard({ projectKey, ticket, lane, movable = true, dragging = false, dragProps, onMove }: Props) {
  const [menuOpen, setMenuOpen] = useState(false);
  const marker = leadMarker(ticket.priority);
  const pick = (to: string) => {
    setMenuOpen(false);
    onMove?.(to);
  };
  return (
    <article className={dragging ? 'kcard drag' : 'kcard'} data-id={ticket.id} {...(movable ? dragProps : {})}>
      <span className={marker ? `pri ${marker}` : 'pri'} title={marker ?? undefined} />
      <div className="kbody">
        <div className="mt">
          <span className="tid">{ticket.id}</span>
          <TypeBadge type={ticket.type} />
          {ticket.closedAt && <span className="age">{`closed ${relativeTime(ticket.closedAt)}`}</span>}
          {movable && (
            <button type="button" className="mv" aria-expanded={menuOpen} onClick={() => setMenuOpen((open) => !open)}>Move</button>
          )}
        </div>
        <Link className="tt" to={`/p/${projectKey}/t/${ticket.id}`} draggable={false}>{ticket.title}</Link>
        {movable && menuOpen && <MoveMenu lane={lane} onPick={pick} />}
      </div>
    </article>
  );
}
