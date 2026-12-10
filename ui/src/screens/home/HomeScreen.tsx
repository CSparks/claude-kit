// Home (/): the cross-project waiting board. A page head with the summary and the All boards link, then one column of project
// panels, the most recently active first; the first OPEN_PANELS show their newest items and the rest start closed.

import { Link } from 'react-router-dom';
import { ErrorState, Loading } from '../../components/AsyncState';
import { QuestionsBanner } from '../../components/QuestionsBanner';
import { useAsync } from '../../lib/useAsync';
import { keyFromId } from '../../lib/ids';
import { getProjects, getWaiting } from '../../services/api';
import type { ProjectSummary, WaitingGroup } from '../../types';
import { HomePanel } from './HomePanel';
import './Home.css';

const OPEN_PANELS = 6;

const plural =(n: number, word: string) => `${n} ${word}${n === 1 ? '' : 's'}`;

function projectKeyOf(group: WaitingGroup, projects: ProjectSummary[]): string {
  const known = projects.find((p) => p.name === group.project);
  if (known) return known.key;
  const firstId = group.items.find((item) => item.id)?.id;
  return firstId ? keyFromId(firstId) : group.project;
}

export function HomeScreen() {
  const waiting = useAsync(getWaiting, []);
  const projects = useAsync(getProjects, []);

  if (waiting.loading || projects.loading) return <Loading label="Loading the review board…" />;
  if (waiting.error) return <ErrorState message={waiting.error} onRetry={waiting.reload} />;

  const groups = waiting.data ?? [];
  const known = projects.data ?? [];
  const total = groups.reduce((n, g) => n + g.items.length, 0);
  const activity = (g: WaitingGroup) => known.find((p) => p.name === g.project)?.lastActivity ?? '';
  const ordered = [...groups].sort((a, b) => activity(b).localeCompare(activity(a)) || a.label.localeCompare(b.label));

  return (
    <div className="hp page-col">
      <QuestionsBanner />
      <header className="hhead">
        <h1>Waiting on you</h1>
        <p className="sub">{plural(total, 'item')} across {plural(groups.length, 'project')}</p>
        <Link className="all" to="/all">All boards</Link>
      </header>

      {groups.length === 0 ? (
        <div className="empty-state">Nothing is waiting on you. Inbox zero across every project.</div>
      ) : (
        <>
          <div className="home">
            {ordered.map((g, i) => <HomePanel key={g.project} group={g} projectKey={projectKeyOf(g, known)} startOpen={i < OPEN_PANELS} />)}
          </div>
        </>
      )}
    </div>
  );
}
