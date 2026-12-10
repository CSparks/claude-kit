// The + Project list: opens under the + Project button, clamped inside the screen with a 12px edge.
// Choosing a project opens it as a tab; an outside press or Escape closes the list.

import { useLayoutEffect, useRef, type RefObject } from 'react';
import { ProjectChoices } from './ProjectChoices';
import { useDismiss } from './useDismiss';
import { useTabs } from './TabsProvider';
import './ProjectPicker.css';

const EDGE_PX = 12;
const HINT = 'Opens as a tab. Pin it to bring it back after a refresh.';

export function ProjectPicker({ anchor, onClose }: { anchor: RefObject<HTMLElement | null>; onClose: () => void }) {
  const { projects, pinnedKeys, open } = useTabs();
  const box = useRef<HTMLDivElement>(null);
  useDismiss(onClose, [box, anchor]);

  useLayoutEffect(() => {
    const el = box.current;
    const button = anchor.current;
    if (!el || !button || !el.parentElement) return;
    const wrap = el.parentElement.getBoundingClientRect();
    const x = button.getBoundingClientRect().left - wrap.left;
    el.style.left = `${Math.max(EDGE_PX, Math.min(x, wrap.width - el.offsetWidth - EDGE_PX))}px`;
  }, [anchor]);

  const choose = (key: string) => { open(key); onClose(); };
  return (
    <div className="picker" ref={box} role="dialog" aria-label="Open a project">
      <ProjectChoices projects={projects} pinnedKeys={pinnedKeys} onChoose={choose} hint={HINT} autoFocus />
    </div>
  );
}
