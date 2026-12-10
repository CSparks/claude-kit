// The Questions toolbar: the search (typed text reaches the address after a short pause), the four status buttons and, on the
// top bar page only, the project select. A status in the address outside the four buttons is sent as is and marks no button.

import { useEffect, useState } from 'react';
import type { QuestionProject } from '../../types';

const SEARCH_DELAY_MS = 250;
const STATUS_BUTTONS: Array<[string, string]> = [['', 'All'], ['open', 'Open'], ['unseen', 'New answers'], ['answered', 'Answered']];

interface Props {
  search: string;
  status: string;
  project: string;
  projects: QuestionProject[];
  projectFree: boolean;
  onChange: (next: Record<string, string>) => void;
}

export function QuestionFilters({ search, status, project, projects, projectFree, onChange }: Props) {
  const [typed, setTyped] = useState(search);
  useEffect(() => {
    if (typed === search) return undefined;
    const timer = setTimeout(() => onChange({ q: typed, page: '' }), SEARCH_DELAY_MS);
    return () => clearTimeout(timer);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [typed, search]);

  const known = projects.some((p) => p.name === project);
  return (
    <div className="questions-filters">
      <label>Search
        <input className="input" type="search" value={typed} onChange={(e) => setTyped(e.target.value)} placeholder="words in a question or an answer" autoFocus />
      </label>
      <div className="seg">
        {STATUS_BUTTONS.map(([value, label]) => (
          <button key={label} type="button" className={status === value ? 'on' : ''} aria-pressed={status === value} onClick={() => onChange({ status: value, page: '' })}>{label}</button>
        ))}
      </div>
      {projectFree && (
        <label>Project
          <select className="input" value={project} onChange={(e) => onChange({ project: e.target.value, page: '' })}>
            <option value="">All projects</option>
            {project && !known && <option value={project}>{project}</option>}
            {projects.map((p) => <option key={p.name} value={p.name}>{p.label} ({p.open} open of {p.total})</option>)}
          </select>
        </label>
      )}
    </div>
  );
}
