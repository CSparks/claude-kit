// One ticket as an Overview row: [priority marker in the lead panel] id, title cut to the width. No age.

import { Link } from 'react-router-dom';
import { leadMarker } from '../../lib/lanes';
import type { TicketListItem } from '../../types';
import { rowClass } from './rowClass';

interface Props {
  projectKey: string;
  ticket: TicketListItem;
  lead: boolean;
  over: boolean;
}

export function TicketRow({ projectKey, ticket, lead, over }: Props) {
  const marker = leadMarker(ticket.priority);
  return (
    <Link className={rowClass(over)} to={`/p/${projectKey}/t/${ticket.id}`}>
      {lead && <span className={marker ? `pri ${marker}` : 'pri'} title={marker ?? undefined} />}
      <span className="tid">{ticket.id}</span>
      <span className="tt">{ticket.title}</span>
    </Link>
  );
}
