// The filter row above a screen. `className` names the screen's own toolbar class for its field rules.

import type { ReactNode } from 'react';
import './Toolbar.css';

export function Toolbar({ className = '', children }: { className?: string; children: ReactNode }) {
  return <div className={`toolbar ${className}`.trim()}>{children}</div>;
}
