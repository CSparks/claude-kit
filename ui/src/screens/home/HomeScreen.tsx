// Home (/): the cross-project waiting board. A page head with the summary and the All boards link, a row of project names that
// jumps to a panel, then one panel per project in as many 340px columns as the width allows.

import { Link } from 'react-router-dom';
import { ErrorState, Loading } from '../../components/AsyncState';
import { QuestionsBanner } from '../../components/QuestionsBanner';
import { useAsync } from '../../lib/useAsync';
import { keyFromId } from '../../lib/ids';
import { getProjects, getWaiting } from '../../services/api';
import type { ProjectSummary, WaitingGroup } from '../../types';
import { HomePanel } from './HomePanel';
import './Home.css';

const plural = (n: number, word: string) => `${n} ${word}${n === 1 ? '' : 's'}`;

function projectKeyOf(group: WaitingGroup, projects: ProjectSummary[]): string {
  const known = projects.find((p) => p.name === group.project);
  if (known) return known.key;
  const firstId = group.items.find((item) => item.id)?.id;
  return firstId ? keyFromId(firstId) : group.project;
}

function jumpTo(project: string) {
  document.getElementById(`waiting-${project}`)?.scrollIntoView();
}

export function HomeScreen() {
  const waiting = useAsync(getWaiting, []);
  const projects = useAsync(getProjects, []);

  if (waiting.loading || projects.loading) return <Loading label="Loading the review board…" />;
  if (waiting.error) return <ErrorState message={waiting.error} onRetry={waiting.reload} />;

  const groups = waiting.data ?? [];
  const known = projects.data ?? [];
  const total = groups.reduce((n, g) => n + g.items.length, 0);

  return (
    <div className="hp">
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
          <nav className="jump" aria-label="Projects">
            {groups.map((g) => (
              <a key={g.project} href={`#waiting-${g.project}`} onClick={(e) => { e.preventDefault(); jumpTo(g.project); }}>
                {g.label} <span className="n">{g.items.length}</span>
              </a>
            ))}
          </nav>
          <div className="home">
            {groups.map((g) => <HomePanel key={g.project} group={g} projectKey={projectKeyOf(g, known)} />)}
          </div>
        </>
      )}
    </div>
  );
}
