// The tickets one Kanban shows: the open ones plus those closed in the Done window. They reload on mount, on window focus and
// whenever the app announces a project change (every move does); that reload is the only way a Done card ages off. `loading`
// and `error` describe only the first answer, so a reload never blanks the board.

import { useMemo } from 'react';
import { DONE_WINDOW_HOURS } from '../../lib/lanes';
import { useAsync } from '../../lib/useAsync';
import { useReloadOn } from '../../lib/useReloadOn';
import { getTickets, PROJECTS_CHANGED_EVENT } from '../../services/api';
import type { TicketListItem } from '../../types';

const RELOAD_EVENTS = ['focus', PROJECTS_CHANGED_EVENT] as const;
const NONE: TicketListItem[] = [];

export function useBoardTickets(key: string) {
  const { data, loading, error, reload } = useAsync(() => getTickets(key, { closedWithinHours: DONE_WINDOW_HOURS }), [key]);
  useReloadOn(reload, RELOAD_EVENTS);
  return useMemo(
    () => ({ tickets: data ?? NONE, loading: loading && !data, error: data ? null : error, reload }),
    [data, loading, error, reload],
  );
}
