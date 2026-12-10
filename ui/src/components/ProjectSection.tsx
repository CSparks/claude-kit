// One collapsible project section on the /all view: a heading (proper name and open/review counts) over that
// project's four lanes, drawn with the shared board column and card (not movable). Each section owns its ticket
// fetch so a slow project never blocks the rest, and defers it until the first expand; the body then stays
// mounted (hidden while collapsed) so re-expanding is instant. Collapse is remembered per project in
// localStorage and every section starts collapsed.

import { useCallback, useMemo, useState } from 'react';
import { getTickets } from '../services/api';
import { useAsync } from '../lib/useAsync';
import { buildLanes } from '../screens/kanban/buildLanes';
import { KanbanColumn } from '../screens/kanban/KanbanColumn';
import type { ProjectSummary, TicketListItem } from '../types';
import { Loading, ErrorState } from './AsyncState';
import './ProjectSection.css';

const COLLAPSE_PREFIX = 'ck.all.collapsed.';
const ALL_TYPES = 'all';
const NO_FILTER = '';
const NO_TICKETS = 'No tickets';
const laneOfStatus = (ticket: TicketListItem) => ticket.status;

function readCollapsed(key: string, fallback: boolean): boolean {
  try {
    const v = localStorage.getItem(COLLAPSE_PREFIX + key);
    return v === null ? fallback : v === '1';
  } catch {
    return fallback; // storage blocked (private mode) — fall back to the default, never throw
  }
}

function writeCollapsed(key: string, collapsed: boolean): void {
  try {
    localStorage.setItem(COLLAPSE_PREFIX + key, collapsed ? '1' : '0');
  } catch {
    // storage unavailable (quota / private mode) — collapse just won't persist this session
  }
}

export function ProjectSection({ project }: { project: ProjectSummary }) {
  const [collapsed, setCollapsed] = useState(() => readCollapsed(project.key, true));
  const [mounted, setMounted] = useState(() => !readCollapsed(project.key, true));

  const toggle = () => {
    setCollapsed((c) => {
      const next = !c;
      writeCollapsed(project.key, next);
      if (!next) setMounted(true); // first expand mounts the body; it then stays mounted
      return next;
    });
  };

  return (
    <section className={`project-section${collapsed ? ' is-collapsed' : ''}`}>
      <button className="project-section-head" onClick={toggle} aria-expanded={!collapsed}>
        <span className="project-section-caret" aria-hidden="true">{collapsed ? '▸' : '▾'}</span>
        <span className="project-section-name">{project.displayName}</span>
        <span className="project-section-counts">
          <span className="project-section-open">{project.openCount} open</span>
          {project.reviewCount > 0 && (
            <span className="project-section-review">{project.reviewCount} waiting</span>
          )}
        </span>
      </button>
      {mounted && (
        <div className="project-section-body" hidden={collapsed}>
          <ProjectSectionBody project={project} />
        </div>
      )}
    </section>
  );
}

function ProjectSectionBody({ project }: { project: ProjectSummary }) {
  const fetchTickets = useCallback(() => getTickets(project.key), [project.key]);
  const { data, loading, error, reload } = useAsync(fetchTickets, [project.key]);
  const lanes = useMemo(
    () => buildLanes({ tickets: data ?? [], priorities: project.priorities, laneOf: laneOfStatus, type: ALL_TYPES, find: NO_FILTER }),
    [data, project.priorities],
  );

  if (loading) return <Loading label={`Loading ${project.displayName}…`} />;
  if (error) return <ErrorState message={error} onRetry={reload} />;

  return (
    <div className="kb kb-all">
      {lanes.map(({ lane, tickets }) => (
        <KanbanColumn key={lane.status} lane={lane} tickets={tickets} projectKey={project.key} movable={false} shown doneEmpty={NO_TICKETS} />
      ))}
    </div>
  );
}
