// What compat-run does when it ends hand-write-detect at its time limit (KIT-T1945, KIT-T1948): a call that can write and
// that nothing judged is refused, never let through. Before the call, the call does not run. After it, a call whose tree
// comparison never finished (its snapshot is still in turn state) goes to the hand-write ledger as unjudged, and commit-gate
// holds what it changed. The repo is the one the hook itself would have judged: the command's own directory.
//   timeoutRefusal(payload | null) -> the refusal text, or '' when nothing could have been written by hand: a line that
//     isInertCommand accepts, or that readOnlyLine proves reads only (a pipeline through `xargs sha256sum`, a printing `find`)

import { adopted, excludeFooter, gitRoot } from '../../lib.mjs';
import { isPostEvent, noteUnjudged, snapshotSlot } from '../../lib/hand-writes.mjs';
import { isInertCommand } from '../../lib/inert-command.mjs';
import { readOnlyLine } from './read-only-line.mjs';
import { shellOfTool } from '../../lib/shell-segments.mjs';
import { useCommandDirectory } from '../../lib/stdin.mjs';
import { readTurnState } from '../../lib/turn-state.mjs';

const CHECK = 'source-shell-write';

const refusal = (what) => `
HAND WRITE CHECK: this shell call could not be checked for hand-written source (check-id ${CHECK}): the check passed its time limit.
  ${what}
${excludeFooter(CHECK)}`;

export function timeoutRefusal(payload) {
  if (payload) useCommandDirectory(payload);
  const root = gitRoot();
  if (!adopted(root)) return '';
  if (!payload || !payload.session_id) {
    return refusal('Nothing about the call was read, so it may have run. A commit holding a source file changed since a snapshot left unfinished is refused until Edit or Write re-saves the file.');
  }
  const command = String(payload.tool_input?.command || '');
  const shell = shellOfTool(payload.tool_name);
  if (isInertCommand(command, { root, shell }) || readOnlyLine(command, { root, shell })) return '';
  if (!isPostEvent(payload)) return refusal('The tree was not recorded, so the call did not run. Run it again when the machine is less loaded.');
  const slot = snapshotSlot(payload.session_id, payload.tool_use_id || 'call');
  const before = readTurnState(root, slot);
  if (!before) return '';
  noteUnjudged(root, payload.session_id, { slot, ts: before.ts || Date.now() });
  return refusal('The call ran. A commit holding a source file changed since it began is refused until Edit or Write re-saves the file.');
}
