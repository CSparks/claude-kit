// One mention as an Overview row: a dark dot while unread, @author, the excerpt, and how long ago. Opens the comment.

import { Link } from 'react-router-dom';
import { relativeTime } from '../../lib/time';
import type { Mention } from '../../types';
import { rowClass } from './rowClass';

interface Props {
  projectKey: string;
  mention: Mention;
  over: boolean;
}

export function MentionRow({ projectKey, mention, over }: Props) {
  return (
    <Link className={rowClass(over, mention.unread && 'unread')} to={`/p/${projectKey}/t/${mention.id}#comment-${mention.ordinal}`}>
      <span className={mention.unread ? 'mk new' : 'mk'} />
      <span className="tid">@{mention.author}</span>
      <span className="tt">{mention.excerpt}</span>
      <span className="age">{relativeTime(mention.ts)}</span>
    </Link>
  );
}
