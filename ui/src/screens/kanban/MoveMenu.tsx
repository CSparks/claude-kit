// The Move menu of a card: one button per lane the card can go to (never Done, never its own lane).

import { moveTargets } from '../../lib/lanes';

interface Props {
  lane: string;
  onPick(to: string): void;
}

export function MoveMenu({ lane, onPick }: Props) {
  return (
    <div className="mvmenu">
      {moveTargets(lane).map((target) => (
        <button key={target.status} type="button" onClick={() => onPick(target.status)}>{target.label}</button>
      ))}
    </div>
  );
}
