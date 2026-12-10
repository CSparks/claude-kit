// Native drag and drop of cards onto lanes. A lane is a drop target: a column on wide screens, a lane button on narrow ones.
// Done accepts nothing (its drag events are never cancelled, so the browser shows no drop), and a drag that did not start on a
// card is ignored. `onDrop(id, lane)` runs once per completed drop.

import { useCallback, useRef, useState, type DragEvent } from 'react';
import { DONE_STATUS } from '../../lib/lanes';

export interface CardDragProps {
  draggable: true;
  onDragStart(event: DragEvent): void;
  onDragEnd(): void;
}

export interface LaneDropProps {
  onDragEnter?(event: DragEvent): void;
  onDragOver?(event: DragEvent): void;
  onDragLeave?(event: DragEvent): void;
  onDrop?(event: DragEvent): void;
}

export interface LaneDrop {
  dragId: string | null;
  overLane: string | null;
  cardProps(id: string): CardDragProps;
  laneProps(status: string): LaneDropProps;
}

const NO_DROP: LaneDropProps = {};

export function useLaneDrop(onDrop: (id: string, lane: string) => void): LaneDrop {
  const [dragId, setDragId] = useState<string | null>(null);
  const [overLane, setOverLane] = useState<string | null>(null);
  const dragging = useRef<string | null>(null);

  const finish = useCallback(() => {
    dragging.current = null;
    setDragId(null);
    setOverLane(null);
  }, []);

  const cardProps = useCallback((id: string): CardDragProps => ({
    draggable: true,
    onDragStart: (event) => {
      dragging.current = id;
      event.dataTransfer.effectAllowed = 'move';
      event.dataTransfer.setData('text/plain', id);
      setDragId(id);
    },
    onDragEnd: finish,
  }), [finish]);

  const laneProps = useCallback((status: string): LaneDropProps => {
    if (status === DONE_STATUS) return NO_DROP;
    const hover = (event: DragEvent) => {
      if (!dragging.current) return;
      event.preventDefault();
      event.dataTransfer.dropEffect = 'move';
      setOverLane((current) => (current === status ? current : status));
    };
    return {
      onDragEnter: hover,
      onDragOver: hover,
      onDragLeave: (event) => {
        if (!event.currentTarget.contains(event.relatedTarget as Node | null)) setOverLane((current) => (current === status ? null : current));
      },
      onDrop: (event) => {
        if (!dragging.current) return;
        event.preventDefault();
        const id = dragging.current;
        finish();
        onDrop(id, status);
      },
    };
  }, [finish, onDrop]);

  return { dragId, overLane, cardProps, laneProps };
}
