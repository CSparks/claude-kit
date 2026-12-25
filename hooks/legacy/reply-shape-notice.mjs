#!/usr/bin/env node
// UserPromptSubmit — puts the closing-reply shape in the context before the reply is written (KIT-T1944): the closing-reply
// gate judges a reply he has already read. One line on every prompt of the main thread, task notifications included, with the
// project's own line ceiling; silent where the gate would not judge. Runs as a rider (lib/riders.mjs). Advisory: fails open.

import { adopted, gitRoot, pathExcluded, payload } from '../lib.mjs';
import { expandAsked, shapeHint } from '../lib/closing-reply.mjs';
import { closingLimits } from '../lib/stop-rules-config.mjs';
import { subagentId } from '../lib/subagent-id.mjs';
import { isSystemNotice } from '../lib/turn-transcript.mjs';
import { checkFault } from '../lib/check-fault.mjs';

const CHECK_ID = 'closing-reply';

try {
  const p = await payload();
  if (subagentId(p)) process.exit(0);
  const root = gitRoot();
  if (!adopted(root) || pathExcluded(root, CHECK_ID, '.')) process.exit(0);
  const prompt = String(p.prompt || '');
  if (!isSystemNotice(prompt) && expandAsked(prompt)) process.exit(0);
  process.stdout.write(`${JSON.stringify({ hookSpecificOutput: { hookEventName: 'UserPromptSubmit', additionalContext: shapeHint(closingLimits(root)) } })}\n`);
} catch (e) {
  checkFault('reply-shape-notice', CHECK_ID, e);
}
process.exit(0);
