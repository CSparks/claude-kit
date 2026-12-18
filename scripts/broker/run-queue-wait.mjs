// run-queue-wait.mjs — the core-queue wait of a `builds --run` (KIT-T2065). A run's builds may wait for cores up to the run's
// own limit, apart from it (KIT-T1804), so a run can stand in the queue far past the 5-minute ceiling of KIT-D104 while
// other projects build. That wait is filed once per run as a kit bug carrying the queue readout's own reason for it and who
// held cores, and a run still queued says so in `builds --result`, with how long it has waited and how long it may.
//
//   queueWaitWatch(record, { file?, state?, ceilingMs? }) -> async check(waitedMs) -> the bug filed this call, or null;
//       files once, when the run's summed queue wait first reaches the ceiling; never throws. `state` is the build queue
//       snapshot ({ budget, holds, waiting: [{ cwd, label, reason }] }, build-slot-store.mjs)
//   queuedText(record, waitedMs) -> the line describeRun prints while a build of the run waits for cores

import { LONG_HOLD_MS } from './build-grant.mjs';
import { snapshot } from './build-slot-store.mjs';

const MS_PER_SECOND = 1000;
const MS_PER_MINUTE = 60000;
const HOLDERS_SHOWN = 3;
const COMMAND_CHARS = 120;

async function fileKitBug(bug) {
  const { fileKitBug: file } = await import('../kit-bug.mjs');
  return file(bug);
}

const folder = (p) => String(p || '').replace(/\\/g, '/').replace(/\/+$/, '').toLowerCase();
const inRoot = (ticket, root) => `${folder(ticket.cwd)}/`.startsWith(`${folder(root)}/`);

// build-status.mjs is the `builds` entry and loads this module through detached-run.mjs: a static import back would leave its
// top-level await unsettled, so the holder wording is loaded only when a bug is filed (in the run's worker).
export async function bugForWait(record, waitedMs, state) {
  const { describeHolder } = await import('./build-status.mjs');
  const mine = state.waiting.find((t) => inRoot(t, record.root));
  const why = mine ? mine.reason : 'no build of the run was in the queue at filing';
  const held = state.holds.slice(0, HOLDERS_SHOWN).map((h) => describeHolder(h, state.budget)).join('; ') || 'none';
  const command = String(record.command).replace(/\s+/g, ' ').slice(0, COMMAND_CHARS);
  return {
    shape: `build-budget:queue-wait-over-ceiling:${record.root}`,
    title: `build-budget: a builds --run job waited past the 5-minute ceiling (KIT-D104) for cores: ${record.root}`,
    detail: `waited ${Math.round(waitedMs / MS_PER_MINUTE)} min for cores, still waiting; the queue's reason: ${why}; budget ${state.budget}, holding: ${held}. Run ${record.id} (${command}); its builds may wait up to ${record.limitS} s, the run's own limit (KIT-T1804).`,
    project: record.root,
  };
}

export function queueWaitWatch(record, { file = fileKitBug, state = snapshot, ceilingMs = LONG_HOLD_MS } = {}) {
  let filed = false;
  return async (waitedMs) => {
    if (filed || waitedMs < ceilingMs) return null;
    filed = true;
    try {
      const bug = await bugForWait(record, waitedMs, state());
      await file(bug);
      return bug;
    } catch { return null; }
  };
}

export const queuedText = (record, waitedMs) =>
  `  queued for cores for ${Math.round(waitedMs / MS_PER_SECOND)} s: a build of this run waits up to ${record.limitS} s for cores, not counted in the limit; past ${LONG_HOLD_MS / MS_PER_SECOND} s the wait is filed as a kit bug (\`builds\` shows the queue and its reason now)`;
