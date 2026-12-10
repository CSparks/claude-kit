// quiet-advice — what a Stop hold tells the session to do instead of asking, while the quiet hours run (KIT-T1891, RDG-D277).
// A hold that would say "put it in a questionnaire" says this in the quiet hours, since quiet-hours-gate refuses the
// questionnaire then. The hold itself stands; only its instruction changes.
//   quietNow(root) -> the quiet-hours window (lib/stop-rules-config.mjs) when the gates' clock falls in it, else null
//   quietLine(hours) -> the instruction line for that window
//   askOrQuiet(root, dayLines) -> dayLines outside the quiet hours, [quietLine] inside them

import { inQuietHours, nowDate, quietHours } from './stop-rules-config.mjs';

export function quietNow(root) {
  const hours = quietHours(root);
  return inQuietHours(hours, nowDate()) ? hours : null;
}

export const quietLine = (hours) => `Quiet hours (${hours.label}, RDG-D277): no questionnaire now. Decide each reversible choice yourself and record it in its ticket and the morning rollup, park the rest with the work around it done, and keep working.`;

export function askOrQuiet(root, dayLines) {
  const hours = quietNow(root);
  return hours ? [quietLine(hours)] : dayLines;
}
