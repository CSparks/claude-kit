// Marking mentions read: one by one (`busy` holds the refs in flight) and all at once for `project` ('' is every project).
// Each ack announces the change, which reloads every list and count that shows mentions. A failed ack lands in `failure`.

import { useCallback, useState } from 'react';
import { ackAllMentions, ackMention, announceMentionsChanged } from '../../services/api';
import type { Mention } from '../../types';

export function useMentionAcks(project: string) {
  const [busy, setBusy] = useState<ReadonlySet<string>>(new Set());
  const [ackingAll, setAckingAll] = useState(false);
  const [failure, setFailure] = useState('');

  const guarded = useCallback(async (run: () => Promise<unknown>) => {
    setFailure('');
    try { await run(); announceMentionsChanged(); } catch (error) { setFailure(error instanceof Error ? error.message : 'could not mark read'); }
  }, []);

  const ackOne = useCallback(async (mention: Mention) => {
    setBusy((refs) => new Set(refs).add(mention.ref));
    await guarded(() => ackMention({ projectKey: mention.projectKey, ref: mention.ref }));
    setBusy((refs) => { const rest = new Set(refs); rest.delete(mention.ref); return rest; });
  }, [guarded]);

  const ackAll = useCallback(async () => {
    setAckingAll(true);
    await guarded(() => ackAllMentions({ project }));
    setAckingAll(false);
  }, [guarded, project]);

  return { busy, ackingAll, failure, ackOne, ackAll };
}
