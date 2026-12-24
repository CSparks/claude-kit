// dispatch-context — dispatch-guard checks for agent waste (KIT-D149, KIT-D158); no check looks at context SIZE:
//   agent-waste            WARN on every dispatch: roster agents whose context is mostly avoidable output, for the session
//                          coordinator to retire or redirect.
//   handoff-before-replace BLOCK a dispatch citing a ticket whose wasteful agent has not left the
//                          `Handoff <agent>` block (Jobs:, State:, Next:, Files:) in the ticket Notes.
//                          Escape: [handoff-waived: <reason>].
//
//   wasteWarning(root)                        -> warning text | null
//   handoffBlock({ root, prompt, footer })    -> block message | null
//   ticketsCited(text)                        -> the ticket ids a brief names

import { readAgents } from './lib.mjs';
import { handoffRequest, missingHandoffs, overWaste, wasteFlag } from './lib/agent-context.mjs';
import { TOKENS } from './lib/gate-tokens.mjs';
import { checkFault } from './lib/check-fault.mjs';

export const WASTE_CHECK = 'agent-waste';
export const HANDOFF_CHECK = 'handoff-before-replace';
const WAIVED = TOKENS.handoffWaived.pattern;
export const TICKET_ID = /\b[A-Z][A-Z0-9]+-T\d{1,4}\b/g;

export const ticketsCited = (text) => [...new Set(String(text || '').match(TICKET_ID) || [])];

export function wasteWarning(root) {
  try {
    const over = overWaste(readAgents(root));
    if (!over.length) return null;
    return ['WARNING: agents whose context is mostly avoidable output (KIT-D149): the session coordinator retires or redirects them.', ...over.map((r) => `  ${r.row.id} (${r.row.scope || '?'})${wasteFlag(r.row)}`)].join('\n');
  } catch (e) {
    checkFault('dispatch-guard', WASTE_CHECK, e);
    return null;
  }
}

export function handoffBlock({ root, prompt, footer }) {
  try {
    if (WAIVED.test(prompt)) return null;
    const cited = ticketsCited(prompt);
    if (!cited.length) return null;
    const missing = missingHandoffs(root, readAgents(root), cited);
    if (!missing.length) return null;
    return [
      'BLOCKED: this dispatch replaces an agent flagged for waste that has not written its handoff (KIT-D149).',
      ...missing.map((row) => `  ${row.id} (${row.scope || '?'}) on ${(row.tickets || []).join(', ')}: no "Handoff ${row.id}" block with Jobs:, State:, Next:, Files: in the ticket Notes.`),
      '',
      `Ask for it first: SendMessage the agent with: ${handoffRequest(missing[0])}`,
      'Then dispatch the fresh agent, briefed from the ticket and that handoff. A handoff in a session scratchpad does not count: it dies with the session.',
      'Only if the handoff is impossible: include [handoff-waived: <reason>] in the prompt.',
      '',
      footer,
    ].join('\n');
  } catch (e) {
    checkFault('dispatch-guard', HANDOFF_CHECK, e);
    return null;
  }
}
