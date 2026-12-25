// agents.mjs — delegated work in orientation: the in-flight roster with each agent's running build (KIT-T014, KIT-T178),
// every live agent on the machine (KIT-T461) with this project's unrecorded ones also under In-flight (KIT-D200), orphan background shells (KIT-T455) and the broker's lands (KIT-T276).
// Each part is best-effort.
//
// Work an ended worker left open is listed as an OPEN notice (KIT-T718, KIT-T822, KIT-D132): a finished job, a lost
// job, a Handoff or a dead agent. It is awaiting the maintainer's bill of work; nothing is dispatched or reopened for it.
//
//   agentsSection(ctx)

import { AGENT_STALE_MS, partitionAgents, projectAiDirs, readAgents } from '../../../lib.mjs';
import { handoffLines } from '../../../lib/successor.mjs';
import { reconcileHandbacks } from '../../../lib/handback.mjs';
import { AWAITING_BILL } from '../../../lib/bill-of-work.mjs';
import { formatProgress, progressFor, readProgress } from '../../progress-store.mjs';
import { formatAgentLine, statusOnlyAgents, unlabelledAgents } from '../../../lib/agent-format.mjs';
import { liveAgentLines, liveAgents, terminalAgentIds } from '../live-agents.mjs';
import { ORPHAN_AGE_MIN, excludedIds, orphanLines, orphanShells, projectSlug } from '../../../orphan-shells.mjs';
import { verifyOrphans } from '../../../orphan-verify.mjs';
import { CODEX, LINE_MAX, asBlock, clip } from './common.mjs';

const UNLABELLED_SHOWN = 5;
const MS_PER_MIN = 60000;
const FINISHED_SHOWN = 2;

function rosterSection({ out, root }) {
  try {
    const roster = readAgents(root);
    const now = Date.now();
    const live = readProgress(root, now);
    const { inFlight, finished, stale } = partitionAgents(roster);
    const staleIds = new Set(stale.map((r) => r.id));
    const joined = new Set();
    if (!(inFlight.length || finished.length || live.length)) return;
    out.push('');
    out.push('--- In-flight agents (delegated work; report its state to the maintainer, reattach only inside a signed bill) ---');
    const staleMin = Math.round(AGENT_STALE_MS / MS_PER_MIN);
    const unlabelled = unlabelledAgents(roster);
    if (unlabelled.length) out.push(`!! ${unlabelled.length} agent row(s) carry no model (KIT-T403): ${unlabelled.slice(0, UNLABELLED_SHOWN).map((r) => r.id).join(', ')} — shown as [model?]`);
    const statusOnly = statusOnlyAgents(roster).length;
    if (statusOnly) out.push(`  (${statusOnly} status-only row(s): stops and reconciles with no dispatch recorded - not dispatches, not counted above)`);
    const lineOf = (r) => formatAgentLine(r, { nowMs: now, clipTask: (t) => clip(t, LINE_MAX) });
    for (const r of inFlight) {
      const running = progressFor(live, r.id);
      if (running) joined.add(running);
      // An agent mid-compile is BUSY, not uncollected: the live line outranks the age heuristic (KIT-T178).
      const reattach = CODEX ? '/agents or the agent output' : 'TaskList/output';
      const flag = staleIds.has(r.id) && !running ? ` !! UNCOLLECTED (>${staleMin}m, no completion recorded — tell the maintainer; ${reattach} only inside a signed bill)` : '';
      const busy = running ? ` — running: ${formatProgress(running, now)}` : '';
      out.push(lineOf(r) + busy + flag);
    }
    for (const r of finished.slice(-FINISHED_SHOWN)) out.push(lineOf(r) + ' (collect output if not merged)');
    // A live build whose delegation has no roster row yet: PostToolUse(Task) fires when the result lands, so a
    // synchronous agent is mid-build for its whole life before its dispatch row is written (KIT-T177).
    for (const row of live) {
      if (!joined.has(row)) out.push(`  [running]   ${row.key} — ${formatProgress(row, now)} in ${row.repo || root} (no dispatch row yet)`);
    }
  } catch {
    /* roster unavailable — orientation proceeds without the in-flight-agent view */
  }
}

function successorSection({ out, root }) {
  try {
    const items = reconcileHandbacks(root, readAgents(root));
    if (!items.length) return;
    out.push('', `--- OPEN, ${AWAITING_BILL}: ended workers left work open (notice only; relay it, dispatch and reopen nothing; KIT-D132) ---`);
    for (const item of items) {
      out.push(`  ${item.ticket || item.job}: ${clip(item.text, LINE_MAX)}`);
      if (item.kind === 'successor') for (const line of handoffLines(root, item.ticket, item.agent)) out.push(`    ${clip(line, LINE_MAX)}`);
    }
  } catch {
    /* successor view is best-effort */
  }
}

// This project's live agents with no in-flight roster row (a synchronous dispatch is recorded only when its result
// lands). They are listed beside the In-flight block, which outlasts the machine-wide list under the byte budget (KIT-D200).
function unrecordedOwnAgents(live, root) {
  const recorded = new Set(partitionAgents(readAgents(root)).inFlight.map((r) => r.id));
  return live.filter((a) => a.project === projectSlug(root) && !recorded.has(a.id));
}

export async function agentsSection(ctx) {
  const { out, root } = ctx;
  rosterSection(ctx);
  successorSection(ctx);
  try {
    const live = liveAgents({ terminalIds: terminalAgentIds(projectAiDirs().map((p) => p.aiDir)) });
    const lines = liveAgentLines(live);
    if (lines.length) out.push('', ...lines);
    const own = unrecordedOwnAgents(live, root);
    if (own.length) out.push('', '--- In-flight agents: live in this project, no dispatch row ---', ...liveAgentLines(own).slice(1));
  } catch {
    /* cross-session agent view is best-effort */
  }
  try {
    const project = projectSlug(root);
    const orphans = verifyOrphans(orphanShells({ project, minAgeMin: ORPHAN_AGE_MIN, skip: excludedIds(root) }), { project });
    if (orphans.length) out.push('', '--- In-flight agents: ORPHAN background shells (stop them with TaskStop) ---', ...orphanLines(orphans).map((l) => '  ' + l.replace('ORPHAN SHELLS:', 'ORPHAN')));
  } catch {
    /* orphan-shell scan is best-effort */
  }
  try {
    const { brokerLines } = await import('../../../../scripts/broker/summary.mjs');
    const [status, ...rest] = brokerLines(root);
    if (status) out.push('', asBlock(status), ...rest);
  } catch {
    /* broker summary is best-effort — orientation proceeds without it */
  }
}
