// The live unread-mention count behind the nav badge (KIT-T146). Fetches /api/mentions once, then
// refetches on the MENTIONS_CHANGED_EVENT (an ack from the /mentions page) and on window focus, so
// the badge stays current without a manual reload. Best-effort — a failed fetch reads as 0.

import { getMentions, MENTIONS_CHANGED_EVENT } from '../../services/api';
import { useAsync } from '../../lib/useAsync';
import { useReloadOn } from '../../lib/useReloadOn';

const RELOAD_EVENTS = [MENTIONS_CHANGED_EVENT, 'focus'] as const;

export function useUnreadMentions(): number {
  const { data, reload } = useAsync(() => getMentions(), []);
  useReloadOn(reload, RELOAD_EVENTS);
  return data?.unreadCount ?? 0;
}
