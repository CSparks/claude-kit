// The filters above the board: the ticket type (All, Bug, Feature, Tech-debt) and a find box on id and title.

import { Segmented } from '../../components/toolbar/Segmented';
import { Toolbar } from '../../components/toolbar/Toolbar';
import { TYPE_FILTERS } from '../../lib/lanes';

export type TypeFilter = (typeof TYPE_FILTERS)[number];

const typeLabel = (type: string) => type.charAt(0).toUpperCase() + type.slice(1);
const TYPE_OPTIONS = TYPE_FILTERS.map((type) => ({ value: type, label: typeLabel(type) }));

interface Props {
  type: TypeFilter;
  find: string;
  onType(type: TypeFilter): void;
  onFind(text: string): void;
}

export function KanbanToolbar({ type, find, onType, onFind }: Props) {
  return (
    <Toolbar className="tool">
      <Segmented label="Ticket type" options={TYPE_OPTIONS} value={type} onChange={(value) => onType(value as TypeFilter)} />
      <input type="search" value={find} placeholder="Find a ticket" aria-label="Find a ticket" onChange={(event) => onFind(event.target.value)} />
    </Toolbar>
  );
}
