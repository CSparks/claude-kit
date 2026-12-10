// The time-merged activity stream: a switch over entry kinds (the workflow renderer shape,
// TaskDetail.tsx:80-189) rendering the merge of History events and durable comments oldest-first.
// Comments show author + @mention highlights; an unread mention (mentionsAgent && !acked) gets a
// visible marker so the acting agent sees what is addressed to them.

import { useLayoutEffect, useRef } from 'react';
import type { TicketComment } from '../../types';
import type { ActivityEntry } from '../../lib/activity';
import { friendlyStamp } from '../../lib/stamp';
import { Markdown } from '../Markdown';
import './ActivityStream.css';

// A readable label; the store's exact stamp shows on hover.
function Stamp({ ts }: { ts: string }) {
  return <time className="activity-time" title={ts}>{friendlyStamp(ts)}</time>;
}

const MENTION = /(^|\s)(@[\w-]+)/g;

// Comment text renders as markdown with each @handle in bold (the ones addressed at the viewing agent
// are already surfaced via the unread marker on the whole comment).
const withMentions = (text: string) => text.replace(MENTION, '$1**$2**');

function CommentEntry({ c }: { c: TicketComment }) {
  return (
    <div id={`comment-${c.ordinal}`} className={c.unread ? 'activity-item activity-comment unread' : 'activity-item activity-comment'}>
      <div className="activity-head">
        <span className="activity-kind">comment</span>
        <span className="activity-author">{c.author}</span>
        {c.unread && <span className="unread-badge">unread @mention</span>}
        <Stamp ts={c.ts} />
      </div>
      <Markdown className="activity-body" text={withMentions(c.text)} />
    </div>
  );
}

function HistoryEntry({ event, detail, ts }: { event: string; detail: string; ts: string }) {
  return (
    <div className={`activity-item activity-history event-${event}`}>
      <div className="activity-head">
        <span className="activity-kind">{event}</span>
        <Stamp ts={ts} />
      </div>
      {detail && <Markdown className="activity-body" text={detail} />}
    </div>
  );
}

// A height-limited box that opens on the newest entries (the stream is oldest first).
export function ActivityStream({ entries }: { entries: ActivityEntry[] }) {
  const box = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    if (box.current) box.current.scrollTop = box.current.scrollHeight;
  }, [entries]);
  if (!entries.length) return <p className="muted">No activity yet.</p>;
  return (
    <div className="activity-scroll" ref={box} tabIndex={0} aria-label="Activity, newest at the bottom">
      <div className="activity-stream">
        {entries.map((e, i) =>
          e.kind === 'comment'
            ? <CommentEntry key={`c-${e.comment.ref}`} c={e.comment} />
            : <HistoryEntry key={`h-${i}`} event={e.event} detail={e.detail} ts={e.ts} />,
        )}
      </div>
    </div>
  );
}
