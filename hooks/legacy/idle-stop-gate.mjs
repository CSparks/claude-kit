#!/usr/bin/env node
// Stop — a session never goes idle while signed work is open (KIT-T1889, RDG-D276, RDG-D277). When a loop ruling is in force
// (lib/open-work.mjs openLoops), nothing is live (lib/live-work.mjs: a roster agent under the repo or its submodules, a
// running or queued build, a queued broker job) and the turn scheduled no wakeup, the stop is held once (`stop_hook_active` lets the next one through) with the instruction to dispatch the next loop step or
// schedule a wakeup. His own "stop" or "pause" as the last message passes (toldToStop), so does a subagent. A wakeup scheduled
// in an earlier turn is not seen. Runs as a rider after flush.mjs (lib/riders.mjs). Check-id: idle-stop. Fails open.

import { adopted, excludeFooter, gitRoot, pathExcluded, payload } from '../lib.mjs';
import { hasLiveWork } from '../lib/live-work.mjs';
import { openLoops, toldToStop } from './lib/open-work.mjs';
import { askOrQuiet } from '../lib/quiet-advice.mjs';
import { subagentId } from '../lib/subagent-id.mjs';
import { turnCalls, turnText } from '../lib/turn-text.mjs';
import { checkFault } from '../lib/check-fault.mjs';

const CHECK_ID = 'idle-stop';
const WAKEUP_TOOLS = new Set(['ScheduleWakeup', 'CronCreate']);

try {
  const p = await payload();
  if (p.stop_hook_active || subagentId(p) || !p.transcript_path) process.exit(0);
  const root = gitRoot();
  if (!adopted(root) || pathExcluded(root, CHECK_ID, '.')) process.exit(0);
  const loops = openLoops(root);
  if (!loops.length) process.exit(0);
  if (toldToStop(turnText(p.transcript_path)?.lastUser)) process.exit(0);
  if (hasLiveWork(root)) process.exit(0);
  if (turnCalls(p.transcript_path, WAKEUP_TOOLS).some((c) => !c.denied)) process.exit(0);
  process.stderr.write([
    '',
    `Idle with signed work open (KIT-T1889, RDG-D276, RDG-D277): loop ruling ${loops.join(', ')} is in force, no agent, build or broker job is running and this turn scheduled no wakeup.`,
    'Dispatch the next loop step now (the next fix, critique round or launch check; q gates agent for the tags), or schedule a wakeup.',
    ...askOrQuiet(root, ['Stop only for a question only he can answer (a questionnaire while the rest runs) or a block only he can clear, said plainly.']),
    '',
    excludeFooter(CHECK_ID),
  ].join('\n'));
  process.exit(2);
} catch (e) {
  checkFault('idle-stop-gate', CHECK_ID, e);
}
process.exit(0);
