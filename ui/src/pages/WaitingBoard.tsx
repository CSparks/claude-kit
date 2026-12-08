// The landing page: WAITING ON YOU — the cross-project review board from /api/waiting, the
// clickable form of /prime. Groups by project, each showing its newest few items with "show all"; a row of project names at the
// top jumps to a group. Each review item links into ticket detail (its key derived from the id), its title shown in full.

import { useState } from 'react';
import { Link } from 'react-router-dom';
import { getWaiting } from '../services/api';
import { useAsync } from '../lib/useAsync';
import { keyFromId } from '../lib/ids';
import type { WaitingGroup, WaitingItem } from '../types';
import { Loading, ErrorState } from '../components/AsyncState';
import { QuestionsBanner } from '../components/QuestionsBanner';
import './WaitingBoard.css';

const GROUP_PREVIEW = 5;

function Item({ item }: { item: WaitingItem }) {
  if (item.kind === 'review' && item.id) {
    return (
      <Link className="waiting-item review" to={`/p/${keyFromId(item.id)}/t/${item.id}`}>
        <span className="waiting-kind">review</span>
        <span className="waiting-text">{item.title ?? item.text}</span>
        <span className="waiting-id">{item.id}</span>
      </Link>
    );
  }
  return (
    <div className={`waiting-item ${item.kind}`}>
      <span className="waiting-kind">{item.kind}</span>
      <span className="waiting-text">{item.text}</span>
    </div>
  );
}

function Group({ group }: { group: WaitingGroup }) {
  const [all, setAll] = useState(false);
  const shown = all ? group.items : group.items.slice(0, GROUP_PREVIEW);
  const firstId = group.items.find((i) => i.id)?.id;
  return (
    <section id={`waiting-${group.project}`} className="waiting-group">
      <h2 className="waiting-group-head">
        <Link to={`/p/${firstId ? keyFromId(firstId) : group.project}`}>{group.label}</Link>
        {group.active && <span className="active-dot" title="active project">active</span>}
        <span className="group-count">{group.items.length}</span>
      </h2>
      <div className="waiting-list">
        {shown.map((item, i) => <Item key={i} item={item} />)}
      </div>
      {group.items.length > GROUP_PREVIEW && (
        <button className="btn waiting-more" onClick={() => setAll(!all)}>
          {all ? `Show the newest ${GROUP_PREVIEW}` : `Show all ${group.items.length}`}
        </button>
      )}
    </section>
  );
}

export default function WaitingBoard() {
  const { data, loading, error, reload } = useAsync(getWaiting, []);

  if (loading) return <Loading label="Loading the review board…" />;
  if (error) return <ErrorState message={error} onRetry={reload} />;

  const groups = data ?? [];
  const total = groups.reduce((n, g) => n + g.items.length, 0);

  return (
    <div className="waiting-board">
      <QuestionsBanner />
      <header className="page-header">
        <h1>Waiting on you</h1>
        <p className="page-sub">{total} item{total === 1 ? '' : 's'} across {groups.length} project{groups.length === 1 ? '' : 's'}</p>
      </header>

      {groups.length === 0 ? (
        <div className="empty-state">Nothing is waiting on you. Inbox zero across every project.</div>
      ) : (
        <>
          <nav className="waiting-jump" aria-label="Projects">
            {groups.map((g) => (
              <a key={g.project} href={`#waiting-${g.project}`} onClick={(e) => { e.preventDefault(); document.getElementById(`waiting-${g.project}`)?.scrollIntoView(); }}>
                {g.label} <span className="group-count">{g.items.length}</span>
              </a>
            ))}
          </nav>
          <div className="waiting-groups">
            {groups.map((g) => <Group key={g.project} group={g} />)}
          </div>
        </>
      )}
    </div>
  );
}
