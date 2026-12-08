// The start page's line for the maintainer's questions (KIT-D185): the answers not yet seen and the questions still open,
// live, linking to the Questions page. Shows nothing until the first counts arrive.

import { Link } from 'react-router-dom';
import { useQuestionCounts } from '../lib/useQuestionCounts';
import './QuestionsBanner.css';

const plural = (n: number, word: string) => `${n} ${word}${n === 1 ? '' : 's'}`;

export function QuestionsBanner() {
  const counts = useQuestionCounts();
  if (!counts) return null;
  const parts = [`${plural(counts.unseen, 'answer')} not yet seen`, `${plural(counts.open, 'question')} still open`];
  return (
    <Link to="/questions" className={counts.unseen ? 'questions-banner questions-banner--unseen' : 'questions-banner'}>
      <span className="questions-banner-title">Your questions</span>
      <span className="questions-banner-counts">{parts.join(' · ')}</span>
    </Link>
  );
}
