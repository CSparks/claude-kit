// Small pill stickers for a ticket's facets: status, priority and type. The palette lives in Badge.css (one place for the
// whole app); a type takes a stable hue from its name, drawn from the cool end of the wheel.

import type { CSSProperties } from 'react';
import './Badge.css';

const TYPE_HUES = [190, 170, 215, 245, 275, 305, 335];

function typeHue(type: string): number {
  let sum = 0;
  for (const ch of type) sum = (sum * 31 + ch.charCodeAt(0)) % 9973;
  return TYPE_HUES[sum % TYPE_HUES.length];
}

export function StatusBadge({ status }: { status: string }) {
  return <span className={`badge badge-status status-${status}`}>{status}</span>;
}

export function PriorityBadge({ priority }: { priority: string }) {
  if (!priority) return null;
  return <span className={`badge badge-priority priority-${priority}`}>{priority}</span>;
}

export function TypeBadge({ type }: { type: string }) {
  if (!type) return null;
  return <span className="badge badge-type" style={{ '--th': typeHue(type) } as CSSProperties}>{type}</span>;
}
