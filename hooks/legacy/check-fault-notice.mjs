#!/usr/bin/env node
// UserPromptSubmit rider (lib/riders.mjs) — tells the agent about a check that threw where no channel reached it, at a
// stop or a compaction (KIT-T2218). Always exit 0.

import { payload } from '../lib.mjs';
import { checkFault, takePendingFaults } from '../lib/check-fault.mjs';

try {
  const p = await payload();
  const held = takePendingFaults(p.session_id || '');
  if (held.length) {
    process.stdout.write(JSON.stringify({ hookSpecificOutput: { hookEventName: p.hook_event_name || 'UserPromptSubmit', additionalContext: held.join('\n') } }));
  }
} catch (e) {
  checkFault('check-fault-notice', 'pending-notice', e);
}
