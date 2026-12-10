// One mention: who wrote it, where, when, the excerpt, and its actions. An unread card carries an ink edge and a dot.

import { Link } from 'react-router-dom';
import { relativeTime } from '../../lib/time';
import type { Mention } from '../../types';

interface Props {
  mention: Mention;
  showProject: boolean;
  busy: boolean;
  onAck(mention: Mention): void;
}

export function MentionCard({ mention, showProject, busy, onAck }: Props) {
  const { unread, writable } = mention;
  return (
    <article className={unread ? 'mcard unread' : 'mcard'}>
      <div className="mbody">
        <div className="mt">
          {unread && <span className="mk" role="img" aria-label="unread" />}
          {showProject && <span className="proj">{mention.projectName}</span>}
          <span className="tid">{mention.id}</span>
          <span>@{mention.author}</span>
          <span className="age">{relativeTime(mention.ts)}</span>
        </div>
        <p className="ex">{mention.excerpt}</p>
        <div className="acts">
          <Link className="btn btn-secondary" to={`/p/${mention.projectKey}/t/${mention.id}#comment-${mention.ordinal}`}>Open ticket</Link>
          {unread && writable && <button type="button" className="btn btn-secondary" onClick={() => onAck(mention)} disabled={busy}>{busy ? 'Marking…' : 'Mark read'}</button>}
          {unread && !writable && <span className="muted" title="No local repo on this host">read-only</span>}
        </div>
      </div>
    </article>
  );
}
