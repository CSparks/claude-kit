#!/usr/bin/env node
// UserPromptSubmit — a session refused twice or more by the same read or write check gets one line naming the habit and
// its replacement on its next prompt, once per further refusal (KIT-T1720). Start-up text never reaches a session that
// is already open; this runs as a rider (lib/riders.mjs), which does. It reads the block record of gate-strictness.
// Advisory: fails open.

import { firstSighting } from '../block-once.mjs';
import { payload } from '../lib.mjs';
import { readEvents } from '../lib/gate-strictness.mjs';
import { reminderLine, repeated } from './lib/refused-habits.mjs';
import { subagentId } from '../lib/subagent-id.mjs';
import { checkFault } from '../lib/check-fault.mjs';

try {
  const p = await payload();
  if (p.session_id && !subagentId(p)) {
    const lines = repeated(readEvents(), p.session_id)
      .filter((r) => firstSighting(`habit-${p.session_id}-${r.check}`, String(r.count)))
      .map(reminderLine);
    if (lines.length) process.stdout.write(`${JSON.stringify({ hookSpecificOutput: { hookEventName: 'UserPromptSubmit', additionalContext: lines.join('\n') } })}\n`);
  }
} catch (e) {
  checkFault('habit-reminder-notice', 'habit-reminder', e);
}
process.exit(0);
