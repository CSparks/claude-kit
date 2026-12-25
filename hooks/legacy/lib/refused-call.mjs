// A shell call a PreToolUse hook blocked never ran (compat-core, KIT-T1961). Hooks of one event run side by side, so
// hand-write-detect may have taken its snapshot before or after the blocking hook spoke; either way no Post follows, and
// a snapshot left like that would hold files that changed since for a call that wrote nothing. The refusal is noted in the
// hand-write ledger, which drops that call's snapshot now or when commit-gate finds it.
//   noteRefusedCall(payload) -> void   no-op for any payload that is not a PreToolUse of a shell tool in an adopted repo

import { adopted, gitRoot } from '../../lib.mjs';
import { noteRefused, snapshotSlot } from '../../lib/hand-writes.mjs';
import { useCommandDirectory } from '../../lib/stdin.mjs';

const SHELL_TOOLS = new Set(['Bash', 'PowerShell']);

export function noteRefusedCall(payload) {
  if (payload?.hook_event_name !== 'PreToolUse' || !SHELL_TOOLS.has(payload.tool_name)) return;
  if (!payload.session_id || !payload.tool_use_id) return;
  useCommandDirectory(payload);
  const root = gitRoot();
  if (adopted(root)) noteRefused(root, payload.session_id, snapshotSlot(payload.session_id, payload.tool_use_id));
}
