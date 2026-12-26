// live-roster — the roster rows of a project whose agent still runs (KIT-T1611; the liveness test dispatch-guard used
// alone before, KIT-T177, KIT-T1356).
//
//   liveRosterRows(root, nowMs?) -> the collapsed roster's in-flight rows (lib/agent-roster.mjs readAgents, which
//                                   reconciles dead agents) younger than LIVE_ROW_WINDOW_MS or still writing, whose agent
//                                   the harness did not stop (lib/subagent-transcript.mjs stoppedByHarness), plus the agents a SendMessage
//                                   resumed after their last end whose transcript was written lately (lib/handback-seen.mjs
//                                   resumedAndLive, KIT-T1943): a resume keeps the row terminal, so only that test sees it run
//
// An in-flight row older than the window whose transcript is quiet is treated as abandoned: the harness cannot always report a background agent's
// completion, so an uncollected row would otherwise read as live forever. A row whose agent died with no trace still
// counts until the window ages it out. FAIL-OPEN: a missing or corrupt roster yields no rows.

import { partitionAgents, readAgents } from './agent-roster.mjs';
import { resumedAndLive } from './handback-seen.mjs';
import { isLive, stoppedByHarness } from './subagent-transcript.mjs';

export const LIVE_ROW_WINDOW_MS = 2 * 60 * 60 * 1000;

export function liveRosterRows(root, nowMs = Date.now()) {
  try {
    const { inFlight, finished } = partitionAgents(readAgents(root), nowMs);
    const running = inFlight.filter((r) => {
      const t = Date.parse(r.firstSeen || r.ts || '');
      return Number.isFinite(t) && (nowMs - t < LIVE_ROW_WINDOW_MS || isLive(r, nowMs)) && !stoppedByHarness(r);
    });
    const resumed = finished.filter((r) => resumedAndLive(r, nowMs) && !stoppedByHarness(r));
    return [...running, ...resumed];
  } catch {
    return [];
  }
}
