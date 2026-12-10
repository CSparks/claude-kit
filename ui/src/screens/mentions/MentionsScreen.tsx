// The Mentions screen, one component for two places: a project tab fixes the project (`fixedProjectKey`; every request and
// Mark all read name it, and there is no project control) and the top bar page leaves it free (the choice lives in the address
// as `project`). The filter All / Unread works on the loaded cards and lives in the address as `show`. Cards fill one, two or
// three columns by the width of the screen.

import { useState } from 'react';
import { useSearchParams } from 'react-router-dom';
import { ErrorState, Loading } from '../../components/AsyncState';
import { Segmented } from '../../components/toolbar/Segmented';
import { Toolbar } from '../../components/toolbar/Toolbar';
import { MentionCard } from './MentionCard';
import { useMentionAcks } from './useMentionAcks';
import { useMentionsData } from './useMentionsData';
import './Mentions.css';

const PAGE = 25;
const SHOW_UNREAD = 'unread';
const SHOW_OPTIONS = [{ value: '', label: 'All' }, { value: SHOW_UNREAD, label: 'Unread' }];

export function MentionsScreen({ fixedProjectKey }: { fixedProjectKey?: string }) {
  const [params, setParams] = useSearchParams();
  const project = fixedProjectKey ?? params.get('project') ?? '';
  const show = params.get('show') ?? '';
  const { data, loading, error, reload } = useMentionsData(project);
  const { busy, ackingAll, failure, ackOne, ackAll } = useMentionAcks(project);
  const [limit, setLimit] = useState(PAGE);

  const change = (key: string, value: string) => setParams((old) => {
    const next = new URLSearchParams(old);
    if (value) next.set(key, value); else next.delete(key);
    return next;
  }, { replace: true });

  if (!data) return error ? <ErrorState message={error} onRetry={reload} /> : loading ? <Loading label="Loading mentions…" /> : null;

  const shown = show === SHOW_UNREAD ? data.mentions.filter((m) => m.unread) : data.mentions;
  const known = data.projects.some((p) => p.key === project);
  return (
    <div className="ms page-col">
      <Toolbar className="mentions-filters">
        <Segmented label="Show" options={SHOW_OPTIONS} value={show} onChange={(value) => change('show', value)} />
        {!fixedProjectKey && (
          <label>Project
            <select className="input" value={project} onChange={(e) => change('project', e.target.value)}>
              <option value="">All projects</option>
              {project && !known && <option value={project}>{project}</option>}
              {data.projects.map((p) => <option key={p.key} value={p.key}>{p.name} ({p.unread} unread of {p.total})</option>)}
            </select>
          </label>
        )}
        <span className="count">@{data.agent} · {data.unreadCount} unread of {data.mentions.length}</span>
        <button type="button" className="btn btn-secondary" onClick={ackAll} disabled={ackingAll || data.unreadCount === 0}>{ackingAll ? 'Marking…' : 'Mark all read'}</button>
      </Toolbar>
      {failure && <p className="muted" role="alert">{failure}</p>}
      {shown.length === 0
        ? <p className="muted">{show === SHOW_UNREAD ? 'No unread mentions.' : 'No @mentions.'}</p>
        : (
          <>
            <div className="mg">{shown.slice(0, limit).map((m) => <MentionCard key={m.ref} mention={m} showProject={!fixedProjectKey} busy={busy.has(m.ref)} onAck={ackOne} />)}</div>
            {shown.length > limit && (
              <button type="button" className="more" onClick={() => setLimit(limit + PAGE)}>Show {Math.min(PAGE, shown.length - limit)} more ({shown.length - limit} left)</button>
            )}
          </>
        )}
    </div>
  );
}
