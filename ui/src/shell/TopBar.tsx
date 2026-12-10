// The top bar: the product name, the three things that need the maintainer (Waiting, Questions,
// Mentions, each with a live count) and the user menu. Amber marks a count that needs attention.

import type { ReactNode } from 'react';
import { Link, NavLink } from 'react-router-dom';
import { useQuestionCounts } from '../lib/useQuestionCounts';
import { useUnreadMentions } from '../components/nav/useUnreadMentions';
import { IconMention, IconQuestion, IconWaiting } from './icons';
import { UserMenu } from './UserMenu';
import { useWaitingCount } from './useWaitingCount';
import './TopBar.css';

interface BadgeSpec {
  count: number;
  label: string;
  quiet?: boolean;
}

function TopLink({ to, end, icon, label, badge }: { to: string; end?: boolean; icon: ReactNode; label: string; badge: BadgeSpec | null }) {
  return (
    <NavLink to={to} end={end} className={({ isActive }) => (isActive ? 'att on' : 'att')}>
      {icon}
      <span className="lbl">{label}</span>
      {badge && <span className={badge.quiet ? 'badge quiet' : 'badge'} aria-label={badge.label}>{badge.count}</span>}
    </NavLink>
  );
}

const amber = (count: number, label: string): BadgeSpec | null => (count > 0 ? { count, label: `${count} ${label}` } : null);

export function TopBar() {
  const waiting = useWaitingCount();
  const questions = useQuestionCounts();
  const mentions = useUnreadMentions();

  let questionBadge: BadgeSpec | null = null;
  if (questions?.unseen) questionBadge = { count: questions.unseen, label: `${questions.unseen} unseen answers` };
  else if (questions?.open) questionBadge = { count: questions.open, label: `${questions.open} open questions`, quiet: true };

  return (
    <header className="top">
      <Link to="/" className="brand"><i /><span>claude-kit</span></Link>
      <TopLink to="/" end icon={<IconWaiting />} label="Waiting" badge={amber(waiting, 'waiting')} />
      <TopLink to="/questions" icon={<IconQuestion />} label="Questions" badge={questionBadge} />
      <TopLink to="/mentions" icon={<IconMention />} label="Mentions" badge={amber(mentions, 'unread')} />
      <div className="sp" />
      <UserMenu />
    </header>
  );
}
