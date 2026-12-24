#!/usr/bin/env node
// PreToolUse (AskUserQuestion|request_user_input, through question-gates.mjs) — no questionnaire in the quiet hours (KIT-T1889,
// RDG-D277): between quiet_hours (.ai/config.yml, default 23:00 to 09:00 local time) the call is refused with the reason
// QUIET_REASON. A question only he can answer in an emergency passes with the emergency tag in its text, unless
// quiet_hours_emergency is false. Check-id: quiet-hours. exit 2 = block, 0 = allow; fails open on any error.

import { adopted, excludeFooter, gitRoot, pathExcluded, readStdin } from './lib.mjs';
import { TOKENS } from './lib/gate-tokens.mjs';
import { checkFault } from './lib/check-fault.mjs';
import { QUIET_REASON, inQuietHours, nowDate, quietHours } from './lib/stop-rules-config.mjs';

const CHECK_ID = 'quiet-hours';

try {
  const payload = JSON.parse((await readStdin()) || '{}');
  const questions = payload?.tool_input?.questions;
  const root = gitRoot(payload.cwd || undefined);
  if (!Array.isArray(questions) || !adopted(root) || pathExcluded(root, CHECK_ID, '.')) process.exit(0);
  const hours = quietHours(root);
  if (!inQuietHours(hours, nowDate())) process.exit(0);
  if (hours.emergency && questions.some((q) => TOKENS.emergency.pattern.test(String(q?.question || '')))) process.exit(0);
  process.stderr.write([
    `BLOCKED: ${QUIET_REASON} (KIT-T1889, RDG-D277; quiet hours ${hours.label}).`,
    'Record each reversible choice you make in its ticket and in the morning rollup; a choice that cannot be reversed stays parked with the work around it done.',
    hours.emergency ? `A question only he can answer, in an emergency: ${TOKENS.emergency.form} in the question text.` : 'The emergency exemption is off in this project (quiet_hours_emergency: false).',
    '',
    excludeFooter(CHECK_ID),
  ].join('\n'));
  process.exit(2);
} catch (e) {
  checkFault('quiet-hours-gate', CHECK_ID, e);
}
process.exit(0);
