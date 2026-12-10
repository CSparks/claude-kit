// The project head: the project's name, its five page tabs (Overview, Kanban, Questions, Mentions, Settings) and New ticket.
// The head carries the project's colour as --h (the active tab's edge). Counts on the tabs are quiet: Kanban always shows its
// open count, Questions and Mentions only above zero. A project that is not registered gets the name line alone.

import { NavLink } from 'react-router-dom';
import type { ProjectSummary } from '../types';
import { NewTicketButton } from './NewTicketButton';
import { hueStyle } from './tabs/hueStyle';
import { useProjectCounts, type ProjectCounts } from './useProjectCounts';
import './ProjectHead.css';

interface PageTab {
  label: string;
  to: string;
  end?: boolean;
  count: number | null;
}

function pageTabs(key: string, project: ProjectSummary, counts: ProjectCounts): PageTab[] {
  const base = `/p/${key}`;
  return [
    { label: 'Overview', to: base, end: true, count: null },
    { label: 'Kanban', to: `${base}/kanban`, count: project.openCount },
    { label: 'Questions', to: `${base}/questions?project=${encodeURIComponent(project.name)}`, count: counts.questionsOpen(project.name) || null },
    { label: 'Mentions', to: `${base}/mentions`, count: counts.mentionsUnread(key) || null },
    { label: 'Settings', to: `${base}/settings`, count: null },
  ];
}

export function ProjectHead({ hueKey, name, project }: { hueKey: string; name: string; project: ProjectSummary | null }) {
  const counts = useProjectCounts();
  return (
    <section className={project ? 'phead' : 'phead bare'} style={hueStyle(hueKey)} aria-label="Project">
      <h1>{name}</h1>
      {project && (
        <>
          <div className="acts"><NewTicketButton project={project} /></div>
          <nav className="ptabs" aria-label="Project pages">
            {pageTabs(project.key, project, counts).map((t) => (
              <NavLink key={t.label} to={t.to} end={t.end} className={({ isActive }) => (isActive ? 'on' : undefined)}>
                <span>{t.label}</span>
                {t.count !== null && <b className="badge dim">{t.count}</b>}
              </NavLink>
            ))}
          </nav>
        </>
      )}
    </section>
  );
}
