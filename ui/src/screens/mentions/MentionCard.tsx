// One mention as a compact row: an unread dot, then who wrote it, where and when, with the excerpt cut to two lines. The row
// opens the ticket at the comment; an unread mention carries a small Mark read button beside it.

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
      <Link className="mmain" to={`/p/${mention.projectKey}/t/${mention.id}#comment-${mention.ordinal}`}>
        <span className="mt">
          {unread && <span className="mk" role="img" aria-label="unread" />}
          {showProject && <span className="proj">{mention.projectName}</span>}
          <span className="tid">{mention.id}</span>
          <span>@{mention.author}</span>
          <span className="age">{relativeTime(mention.ts)}</span>
        </span>
        <span className="ex">{mention.excerpt}</span>
      </Link>
      {unread && writable && (
        <button type="button" className="btn btn-secondary mack" onClick={() => onAck(mention)} disabled={busy}>{busy ? 'Marking…' : 'Mark read'}</button>
      )}
      {unread && !writable && <span className="muted mack" title="No local repo on this host">read-only</span>}
    </article>
  );
}
