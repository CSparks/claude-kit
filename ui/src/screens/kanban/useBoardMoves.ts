// Moving cards between lanes. `request` plans the move: a forward move writes at once, a backward move opens the reason dialog,
// a move into or out of Done does nothing. While the write runs the card sits in its target lane; a refusal puts it back and
// shows the server's message until dismissed. A success toasts briefly and announces the change, which reloads the board (and
// the tab and head counts) once; a refusal reloads the board directly. The card keeps its new lane until fresh data arrives.

import { useCallback, useEffect, useState } from 'react';
import { MOVE_TOAST_MS, planMove, STATUS_LABELS } from '../../lib/lanes';
import { useIdentity } from '../../lib/identity';
import { announceProjectsChanged, postStatus } from '../../services/api';
import { useToast } from '../../shell/Toast';
import type { TicketListItem } from '../../types';

interface Placement {
  to: string;
  settled: boolean;
}

export interface ReasonRequest {
  ticket: TicketListItem;
  to: string;
}

export function useBoardMoves(key: string, reload: () => void, tickets: TicketListItem[]) {
  const toast = useToast();
  const { alias } = useIdentity();
  const [placed, setPlaced] = useState<Record<string, Placement>>({});
  const [reasonFor, setReasonFor] = useState<ReasonRequest | null>(null);

  useEffect(() => {
    setPlaced((current) => {
      const open = Object.entries(current).filter(([, p]) => !p.settled);
      return open.length === Object.keys(current).length ? current : Object.fromEntries(open);
    });
  }, [tickets]);

  const laneOf = useCallback((ticket: TicketListItem) => placed[ticket.id]?.to ?? ticket.status, [placed]);

  const write = useCallback(async (ticket: TicketListItem, to: string, reason?: string) => {
    const settle = (settled: boolean) => setPlaced((current) => ({ ...current, [ticket.id]: { to, settled } }));
    settle(false);
    try {
      await postStatus(key, ticket.id, { status: to, agent: alias, ...(reason ? { comment: { text: reason } } : {}) });
      toast.show(`${ticket.id} moved to ${STATUS_LABELS[to]}`, { ms: MOVE_TOAST_MS });
      settle(true);
      announceProjectsChanged();
    } catch (failure) {
      setPlaced((current) => Object.fromEntries(Object.entries(current).filter(([id]) => id !== ticket.id)));
      toast.show(failure instanceof Error ? failure.message : 'The move failed');
      reload();
    }
  }, [key, alias, toast, reload]);

  const request = useCallback((ticket: TicketListItem, to: string) => {
    const plan = planMove(laneOf(ticket), to);
    if (plan === 'direct') void write(ticket, to);
    else if (plan === 'needs-reason') setReasonFor({ ticket, to });
  }, [laneOf, write]);

  const confirm = useCallback((text: string) => {
    if (!reasonFor) return;
    setReasonFor(null);
    void write(reasonFor.ticket, reasonFor.to, text.trim());
  }, [reasonFor, write]);

  const cancel = useCallback(() => setReasonFor(null), []);

  return { laneOf, request, reasonFor, confirm, cancel };
}
