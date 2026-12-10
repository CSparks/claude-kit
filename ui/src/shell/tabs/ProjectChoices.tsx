// A find box and the projects it leaves, most recent activity first. Shared by the desktop picker and the phone sheet.
// The find matches the display name and the folder name; the project key is never shown.

import { useState } from 'react';
import type { ProjectSummary } from '../../types';
import { IconPin } from '../icons';
import { hueStyle } from './hueStyle';
import './ProjectChoices.css';

interface Props {
  projects: ProjectSummary[];
  pinnedKeys: string[];
  onChoose: (key: string) => void;
  hint?: string;
  autoFocus?: boolean;
}

const fits = (p: ProjectSummary, needle: string) => `${p.displayName} ${p.name}`.toLowerCase().includes(needle);

// Newest activity first; a project with no history sorts last, ties fall to the display name.
const byActivity = (a: ProjectSummary, b: ProjectSummary) =>
  (b.lastActivity ?? '').localeCompare(a.lastActivity ?? '') || a.displayName.localeCompare(b.displayName);

export function ProjectChoices({ projects, pinnedKeys, onChoose, hint, autoFocus }: Props) {
  const [find, setFind] = useState('');
  const needle = find.trim().toLowerCase();
  const rows = projects.filter((p) => fits(p, needle)).sort(byActivity);
  return (
    <>
      <input className="pfind" placeholder="Find a project" aria-label="Find a project" autoComplete="off" autoFocus={autoFocus} value={find} onChange={(e) => setFind(e.target.value)} />
      {hint && <div className="hint">{hint}</div>}
      <div className="plist">
        {rows.map((p) => (
          <button key={p.key} type="button" className="it" style={hueStyle(p.key)} onClick={() => onChoose(p.key)}>
            <span className="dot" />
            <span className="nm">{p.displayName}</span>
            {pinnedKeys.includes(p.key) && <span className="pinmark" title="Pinned"><IconPin on /></span>}
            <small>{p.openCount} open</small>
            {p.reviewCount > 0 && <b className="badge">{p.reviewCount}</b>}
          </button>
        ))}
        {rows.length === 0 && <div className="hint">No project matches</div>}
      </div>
    </>
  );
}
