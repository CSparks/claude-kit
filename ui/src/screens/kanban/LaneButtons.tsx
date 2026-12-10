// The narrow screens' lane buttons: label and count of each lane, equal widths, pinned above the one lane shown. A card dropped
// on a button (mouse, or long-press touch) moves to that lane.

import type { Lane } from '../../lib/lanes';
import type { LaneDrop } from './useLaneDrop';

interface Props {
  lanes: Array<{ lane: Lane; count: number }>;
  current: string;
  drop: LaneDrop;
  onPick(status: string): void;
}

export function LaneButtons({ lanes, current, drop, onPick }: Props) {
  return (
    <div className="seg lanes">
      {lanes.map(({ lane, count }) => (
        <button
          key={lane.status}
          type="button"
          data-st={lane.status}
          className={[current === lane.status ? 'on' : '', drop.overLane === lane.status ? 'over' : ''].filter(Boolean).join(' ')}
          aria-pressed={current === lane.status}
          onClick={() => onPick(lane.status)}
          {...drop.laneProps(lane.status)}
        >
          <span>{lane.label}</span>
          <b className="c">{count}</b>
        </button>
      ))}
    </div>
  );
}
