// The Questions base tab (KIT-D185): the maintainer's questions and their answers, with a live badge of the answers not yet
// seen (or, when there are none, the questions still open).

import { NavLink } from 'react-router-dom';
import { useQuestionCounts } from '../../lib/useQuestionCounts';

export function QuestionsTab() {
  const counts = useQuestionCounts();
  const badge = counts ? counts.unseen || counts.open : 0;
  const label = counts?.unseen ? `${counts.unseen} unseen answers` : `${counts?.open ?? 0} open questions`;
  return (
    <NavLink to="/questions" className={({ isActive }) => (isActive ? 'tab tab--base active' : 'tab tab--base')}>
      Questions
      {badge > 0 && <span className="tab-badge" aria-label={label}>{badge}</span>}
    </NavLink>
  );
}
