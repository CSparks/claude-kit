#!/usr/bin/env node
// UserPromptSubmit — tells the maintainer and the session, before dispatches stop, that the model capability table is near
// its refresh limit (KIT-T339, KIT-T1875). Orient says so only at session start and the dispatch warning reaches only the
// session, so a long-lived session met the block cold. From STALE_WARN_LEAD_DAYS before the limit, and again once it is
// past, the prompt carries a plain line for the maintainer (systemMessage) and the clearing steps for the session
// (additionalContext), once per session per state. Runs as a rider (lib/riders.mjs). Advisory: never blocks; fails open;
// subagents and repos without a store are skipped. The 7-day period and the exemption rules are the dispatch gate's.

import { adopted, gitRoot, payload, pathExcluded } from '../lib.mjs';
import { STALE_TABLE_CHECK, staleNotice, staleState } from '../lib/capability-stale.mjs';
import { capabilityStatus } from '../../scripts/model-lineup.mjs';
import { readTurnState, writeTurnState } from '../lib/turn-state.mjs';
import { subagentId } from '../lib/subagent-id.mjs';
import { checkFault } from '../lib/check-fault.mjs';

const SLOT = 'capability-stale-told';

try {
  const p = await payload();
  if (subagentId(p)) process.exit(0);
  const root = gitRoot();
  if (!root || !adopted(root) || pathExcluded(root, STALE_TABLE_CHECK, root)) process.exit(0);
  const status = capabilityStatus();
  const state = staleState(status);
  if (!state) process.exit(0);
  const told = { session: p.session_id || 'nosession', state, asOf: status.asOf };
  const before = readTurnState(root, SLOT);
  if (before && before.session === told.session && before.state === told.state && before.asOf === told.asOf) process.exit(0);
  writeTurnState(root, told, SLOT);
  const { forChris, forSession } = staleNotice(state, status);
  process.stdout.write(`${JSON.stringify({ systemMessage: forChris, hookSpecificOutput: { hookEventName: p.hook_event_name || 'UserPromptSubmit', additionalContext: forSession } })}\n`);
} catch (e) {
  checkFault('capability-stale-notice', STALE_TABLE_CHECK, e);
}
process.exit(0);
