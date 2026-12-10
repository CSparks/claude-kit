// The inline style that gives an element its project's colour as the --h custom property.

import type { CSSProperties } from 'react';
import { projectColor } from '../../lib/projectHue';

export const hueStyle = (key: string): CSSProperties => ({ '--h': projectColor(key) }) as CSSProperties;

export const NO_HUE = { '--h': 'var(--line)' } as CSSProperties;
