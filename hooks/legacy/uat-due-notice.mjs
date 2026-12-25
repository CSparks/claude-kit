#!/usr/bin/env node
// UserPromptSubmit — tells a long-lived session that its UAT handoff is due before the Stop check of uat-day blocks (KIT-D184,
// KIT-T1875). orient says so only at session start; a session open for days never sees it again. From UAT_WARN_HOURS before
// the limit the prompt carries one line, once per session per handoff (lib/uat-day.mjs dueLine). Runs as a rider
// (lib/riders.mjs). Advisory: never blocks; fails open; subagents and repos without a store are skipped.

import { adopted, gitRoot, payload, pathExcluded } from '../lib.mjs';
import { UAT_CHECK, dueLine, lastHandoff } from '../lib/uat-day.mjs';
import { readTurnState, writeTurnState } from '../lib/turn-state.mjs';
import { subagentId } from '../lib/subagent-id.mjs';
import { checkFault } from '../lib/check-fault.mjs';

const SLOT = 'uat-due-told';

try {
  const p = await payload();
  if (subagentId(p)) process.exit(0);
  const root = gitRoot();
  if (!root || !adopted(root) || pathExcluded(root, UAT_CHECK, root)) process.exit(0);
  const line = dueLine(root);
  if (!line) process.exit(0);
  const told = { session: p.session_id || 'nosession', handoffAt: lastHandoff(root)?.at || '', over: /OVERDUE/.test(line) };
  const before = readTurnState(root, SLOT);
  if (before && before.session === told.session && before.handoffAt === told.handoffAt && before.over === told.over) process.exit(0);
  writeTurnState(root, told, SLOT);
  process.stdout.write(`${JSON.stringify({ hookSpecificOutput: { hookEventName: p.hook_event_name || 'UserPromptSubmit', additionalContext: line } })}\n`);
} catch (e) {
  checkFault('uat-due-notice', UAT_CHECK, e);
}
process.exit(0);
