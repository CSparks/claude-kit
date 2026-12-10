// The mentions of the resolved user, cut to `project` (a project key; '' is every project). Reloads when a mention is acked
// anywhere in the app and when the window regains focus; the list on screen stays while it reloads.

import { getMentions, MENTIONS_CHANGED_EVENT } from '../../services/api';
import { useAsync } from '../../lib/useAsync';
import { useReloadOn } from '../../lib/useReloadOn';

const RELOAD_EVENTS = [MENTIONS_CHANGED_EVENT, 'focus'] as const;

export function useMentionsData(project: string) {
  const state = useAsync(() => getMentions({ project }), [project]);
  useReloadOn(state.reload, RELOAD_EVENTS);
  return state;
}
