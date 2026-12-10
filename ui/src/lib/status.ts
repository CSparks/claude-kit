// The status model for the board + detail controls. The kit flow is todo → doing → review → done
// (config.yml statuses.flow). The API is the enforcement point for per-project human_only/uat
// config: the UI offers the flow transitions and the server's guards (403 human_only, 422 evidence
// floor) decide what actually lands — surfaced inline. `transitionsFor` is the honest set of moves
// to offer from a given status; on `review`, the forward move (accept/close → done) is primary.

import { STATUS_LABELS } from './lanes';

export const STATUS_FLOW = ['todo', 'doing', 'review', 'done'] as const;
export type FlowStatus = (typeof STATUS_FLOW)[number];

export { STATUS_LABELS };

export interface Transition {
  to: string;
  label: string;
  primary: boolean;
}

// The moves offered from each status. On review, → done is the prominent accept/close; the
// backward move is a secondary "send back". Unknown/off-board statuses offer no transitions.
const TRANSITIONS: Record<string, Transition[]> = {
  todo: [{ to: 'doing', label: 'Start', primary: true }],
  doing: [
    { to: 'review', label: 'Submit for review', primary: true },
    { to: 'todo', label: `Back to ${STATUS_LABELS.todo}`, primary: false },
  ],
  review: [
    { to: 'done', label: 'Accept & close', primary: true },
    { to: 'doing', label: 'Send back', primary: false },
  ],
  done: [{ to: 'doing', label: 'Reopen', primary: false }],
};

export function transitionsFor(status: string): Transition[] {
  return TRANSITIONS[status] ?? [];
}

export function statusLabel(status: string): string {
  return STATUS_LABELS[status] ?? status;
}

// A SEND-BACK is any move EARLIER in the flow (review → doing, doing → todo, done → doing). The
// server requires a comment on these (KIT-T147), so the UI reveals an inline reason box for them.
export function isSendBack(from: string, to: string): boolean {
  const fi = STATUS_FLOW.indexOf(from as FlowStatus);
  const ti = STATUS_FLOW.indexOf(to as FlowStatus);
  return fi !== -1 && ti !== -1 && ti < fi;
}
