// Scrolls the tab bar so the active tab sits inside it, clear of the sticky + Project button, with an edge margin.
// Runs in a layout effect when `signature` changes (the active tab, the tab set, a label or count), never on a timer.

import { useLayoutEffect, type RefObject } from 'react';

const EDGE_PX = 12;

export function useKeepTabInView(bar: RefObject<HTMLElement | null>, signature: string): void {
  useLayoutEffect(() => {
    const el = bar.current;
    const tab = el?.querySelector<HTMLElement>('.ptab.active');
    if (!el || !tab) return;
    const reserved = el.querySelector<HTMLElement>('.padd')?.offsetWidth ?? 0;
    const edges = el.getBoundingClientRect();
    const at = tab.getBoundingClientRect();
    if (at.left < edges.left) el.scrollLeft -= edges.left - at.left + EDGE_PX;
    else if (at.right > edges.right - reserved) el.scrollLeft += at.right - (edges.right - reserved) + EDGE_PX;
  }, [bar, signature]);
}
