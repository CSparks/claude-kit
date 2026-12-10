// The filters above the board: the ticket type (All, Bug, Feature, Tech-debt) and a find box on id and title.

import { TYPE_FILTERS } from '../../lib/lanes';

export type TypeFilter = (typeof TYPE_FILTERS)[number];

const typeLabel = (type: string) => type.charAt(0).toUpperCase() + type.slice(1);

interface Props {
  type: TypeFilter;
  find: string;
  onType(type: TypeFilter): void;
  onFind(text: string): void;
}

export function KanbanToolbar({ type, find, onType, onFind }: Props) {
  return (
    <div className="tool">
      <div className="seg" role="group" aria-label="Ticket type">
        {TYPE_FILTERS.map((option) => (
          <button key={option} type="button" className={option === type ? 'on' : undefined} aria-pressed={option === type} onClick={() => onType(option)}>
            {typeLabel(option)}
          </button>
        ))}
      </div>
      <input type="search" value={find} placeholder="Find a ticket" aria-label="Find a ticket" onChange={(event) => onFind(event.target.value)} />
    </div>
  );
}
