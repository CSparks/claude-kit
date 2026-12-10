// The number of review tickets waiting on the maintainer, across every project, for the top bar badge.
// Loaded once and again on window focus. Best-effort: a failed fetch reads as 0.

import { getWaiting } from '../services/api';
import { useAsync } from '../lib/useAsync';
import { useReloadOn } from '../lib/useReloadOn';

const RELOAD_EVENTS = ['focus'] as const;

export function useWaitingCount(): number {
  const { data, reload } = useAsync(getWaiting, []);
  useReloadOn(reload, RELOAD_EVENTS);
  return (data ?? []).reduce((total, group) => total + group.items.filter((item) => item.kind === 'review').length, 0);
}
