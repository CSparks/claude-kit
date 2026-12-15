// What compat-run does when it ends hand-write-detect at its time limit (KIT-T1945): a call nothing judged is refused,
// never let through. Before the call, the call does not run. After it, a call whose tree comparison never finished (its
// snapshot is still in turn state) goes to the hand-write ledger as unjudged, and commit-gate holds what it changed.
//   timeoutRefusal(payload | null) -> the refusal text, or '' when nothing could have been written by hand

import { adopted, excludeFooter, gitRoot } from '../lib.mjs';
import { noteUnjudged, snapshotSlot } from './hand-writes.mjs';
import { isInertCommand } from './inert-command.mjs';
import { shellOfTool } from './shell-segments.mjs';
import { readTurnState } from './turn-state.mjs';

const CHECK = 'source-shell-write';

const refusal = (what) => `
HAND WRITE CHECK: this shell call could not be checked for hand-written source (check-id ${CHECK}): the check passed its time limit.
  ${what}
${excludeFooter(CHECK)}`;

const isPost = (p) => p.hook_event_name === 'PostToolUse' || (p.hook_event_name === undefined && p.tool_response !== undefined);

export function timeoutRefusal(payload) {
  const root = gitRoot();
  if (!adopted(root)) return '';
  if (!payload || !payload.session_id) return refusal('Nothing about the call was received. Run it again.');
  const command = String(payload.tool_input?.command || '');
  const shell = shellOfTool(payload.tool_name);
  if (isInertCommand(command, { root, shell })) return '';
  if (!isPost(payload)) return refusal('The tree was not recorded, so the call did not run. Run it again when the machine is less loaded.');
  const slot = snapshotSlot(payload.session_id, payload.tool_use_id || 'call');
  const before = readTurnState(root, slot);
  if (!before) return '';
  noteUnjudged(root, payload.session_id, { slot, ts: before.ts || Date.now(), command, shell });
  return refusal('The call ran. A commit holding a source file changed since it began is refused until Edit or Write re-saves the file.');
}
