// One question as an Overview row: a dark dot while its answer is unseen, the words asked, and how long ago.

import { Link } from 'react-router-dom';
import { relativeTime } from '../../lib/time';
import type { Question } from '../../types';
import { rowClass } from './rowClass';

interface Props {
  projectKey: string;
  question: Question;
  over: boolean;
}

export function QuestionRow({ projectKey, question, over }: Props) {
  return (
    <Link className={rowClass(over, question.unseen && 'unread')} to={`/p/${projectKey}/questions?sel=${encodeURIComponent(question.id)}`}>
      <span className={question.unseen ? 'mk new' : 'mk'} />
      <span className="tt">{question.words}</span>
      <span className="age">{relativeTime(question.asked)}</span>
    </Link>
  );
}
