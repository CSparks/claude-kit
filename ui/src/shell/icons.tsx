// Line icons for the top bar and the project tabs. Each takes its size from the surrounding CSS and its colour from currentColor.

import type { ReactNode } from 'react';

function Icon({ children, filled = false }: { children: ReactNode; filled?: boolean }) {
  return (
    <svg viewBox="0 0 24 24" fill={filled ? 'currentColor' : 'none'} stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      {children}
    </svg>
  );
}

const PIN_SHAPE = 'M14 3.5l6.5 6.5-3 .9-3.6 4.2.2 3.5-1.4.4-3.4-3.4-5.4 5.4-1-1 5.4-5.4L5.9 11l.4-1.4 3.5.2 4.2-3.6z';

export const IconPin = ({ on = false }: { on?: boolean }) => (
  <Icon filled={on}><path d={PIN_SHAPE} /></Icon>
);

export const IconPlus = () => <Icon><path d="M12 5v14M5 12h14" /></Icon>;

export const IconClose = () => <Icon><path d="M6 6l12 12M18 6L6 18" /></Icon>;

export const IconChevron = () => <Icon><path d="M6 9l6 6 6-6" /></Icon>;

export const IconWaiting = () => (
  <Icon><circle cx="12" cy="12" r="9" /><path d="M12 7v5l3 2" /></Icon>
);

export const IconQuestion = () => (
  <Icon><circle cx="12" cy="12" r="9" /><path d="M9.5 9.5a2.5 2.5 0 1 1 3.5 2.3c-.7.3-1 .9-1 1.7" /><path d="M12 17h.01" /></Icon>
);

export const IconMention = () => (
  <Icon><circle cx="12" cy="12" r="4" /><path d="M16 8v5a3 3 0 0 0 6 0v-1a10 10 0 1 0-4 8" /></Icon>
);
