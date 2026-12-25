#!/usr/bin/env node
// PostToolUse(Task) + SubagentStop + PostToolUse(TaskStop) — record every delegated subagent into the durable on-disk
// roster (.ai/agents.jsonl), so a /clear can never orphan delegated work (KIT-T014 / KIT-D015).
//
// This is the AUTOMATIC capture the ticket prefers: the orchestrator doesn't have to remember
// to log a delegation — the harness fires PostToolUse on the Task tool, and this appends a row
// THEN. SubagentStop appends the terminal row when the agent finishes, so orient's "In-flight
// agents" view collapses to the truth without a round-trip. (When the harness can't supply a
// signal — e.g. a fire-and-forget background handle it never reports back — the row simply stays
// in-flight and orient flags it as uncollected after the stale window: visible, never silent.)
//
// FAIL-OPEN on EVERYTHING (try/catch, exit 0). A durability hook must never wedge a session or
// block a delegation; the worst case is a missing/extra roster row the orchestrator reconciles.

import { gitRoot, adopted, payload, recordAgent, updateAgent, readAgents, ID_CITE_SRC } from '../lib.mjs';
import { endAgent } from '../lib/agent-roster.mjs';
import { agentRef } from '../lib/agent-format.mjs';
import { triageFooter } from '../lib/block-triage.mjs';
import { dispatchTargetRoot } from '../dispatch-target.mjs';
import { declaredReadOnly } from '../dispatch-readonly.mjs';
import { workerPaths } from '../dispatch-worker.mjs';
import { rowModel, isKnownModel, stripModelTag } from '../model-tag.mjs';
import { appendOutcome, outcomeRow } from '../lib/dispatch-ledger.mjs';
import { dispatchJob, modelOverride } from '../dispatch-job.mjs';
import { outcomeFromResponse, outcomeFromTranscript } from '../agent-outcome.mjs';
import { subagentOrphans, orphanLines, killable } from '../orphan-shells.mjs';
import { killOrphanTasks } from './lib/task-kill.mjs';
import { waitingTurn } from './lib/blocks-hit.mjs';
import { ticketsCited } from '../dispatch-context.mjs';
import { wasteFlag } from '../lib/agent-context.mjs';
import { releaseAgent, releaseTree } from '../lib/checkout-holder.mjs';
import { parseDifficulty } from '../lib/difficulty.mjs';
import { checkFault } from '../lib/check-fault.mjs';

const TASK_LABEL_MAX = 140; // clip a pasted brief to a scannable one-liner in the roster
const ID_CITE_RE = new RegExp(ID_CITE_SRC); // at least one ticket/decision id anywhere in the brief

main().catch((e) => {
  checkFault('agent-roster', 'roster', e);
  process.exit(0);
});

async function main() {
  const p = await payload();
  const root = gitRoot();
  if (!adopted(root)) process.exit(0);

  const event = p.hook_event_name || '';
  if (event === 'SubagentStop') {
    recordStop(root, p);
  } else if (p.tool_name === 'TaskStop') {
    recordKill(root, p);
  } else {
    // PostToolUse(Task) (the default wiring) — a delegation just dispatched.
    if (!recordDispatch(root, p)) process.exit(2);
  }
  process.exit(0);
}

// A delegation dispatched. The Task tool_input carries the brief; the exact key names aren't
// contractually frozen, so read defensively across the plausible shapes (description/prompt,
// subagent_type/agent type, run_in_background) rather than hard-coding one. The id we key on is
// whatever handle the response/input exposes (background runs return one); absent that we mint a
// time-based id so the row is still trackable + reconcilable.
// The row is always written in-flight: a synchronous agent's dispatch row lands AFTER its own
// SubagentStop row, and readAgents' terminal ratchet reconciles that ordering on read (KIT-T228).
function recordDispatch(root, p) {
  try {
    if (!p.tool_input) return true; // unparseable payload — fail open
    const inp = p.tool_input || {};
    const resp = p.tool_response || p.tool_result || {};
    const id = firstString(
      resp.agent_id, resp.agentId, resp.task_id, resp.taskId, resp.id,
      inp.agent_id, inp.task_id,
    ) || `agent-${Date.now().toString(36)}`;
    // dispatch-label.mjs requires `description` to carry `[Opus 5] …`, so strip it back off: the model
    // belongs in its own field, not doubled into the task label (KIT-T179).
    const task = clip(stripModelTag(firstString(inp.description, inp.task, inp.title, inp.prompt, inp.message)) || '(no description)', TASK_LABEL_MAX);
    const scope = firstString(inp.subagent_type, inp.agent_type, inp.subagentType, inp.task_name, inp.type) || 'general';
    const background = isBackground(inp);
    // WHICH TREE this agent lands in (KIT-T177). The roster lives in the DISPATCHING repo, so
    // without these two fields a reader cannot tell a colleague in this checkout from an agent
    // with its own worktree or one sent into another repo entirely.
    const isolation = firstString(inp.isolation);
    const targetRoot = dispatchTargetRoot(root, inp);
    // WHAT IT COSTS (KIT-T179). Stored RAW — the alias or full id actually resolved — so the
    // display map in model-tag.mjs stays the one place a lineup rename has to be made.
    const model = rowModel(root, inp, p);
    if (!model || !isKnownModel(model)) {
      process.stderr.write(`BLOCKED: agent roster refused an unlabelled row for ${id} (${scope}): ${model ? `unknown model "${model}"` : 'no resolvable model'} (KIT-T403). Re-dispatch with an explicit model:'sonnet'|'opus'|'haiku'|'fable'.
${triageFooter()}`);
      return false;
    }
    const outputFile = firstString(resp.output_file, resp.outputFile, resp.output_path, resp.outputPath, resp.transcript_path);
    const readOnly = declaredReadOnly(firstString(inp.prompt, inp.message));
    const tickets = ticketsCited(firstString(inp.prompt, inp.message));
    const paths = workerPaths(firstString(inp.prompt, inp.message), targetRoot);
    // WHICH JOB it serves (`[job: fix]` in the brief) and what it cost where the response says (KIT-D080).
    const job = dispatchJob(root, inp);
    const override = modelOverride(firstString(inp.prompt, inp.message));
    const assessed = parseDifficulty(firstString(inp.prompt, inp.message)) || parseDifficulty(inp.description);
    const difficulty = assessed && !assessed.problems.length ? { tier: assessed.tier, sum: assessed.sum, family: assessed.family } : null;
    if (!background && p.session_id) releaseTree(targetRoot, p.session_id); // a synchronous writer has already finished
    recordAgent(root, { id, status: 'in-flight', task, scope, background, isolation, targetRoot, model, ...(job ? { job } : {}), ...(override ? { modelOverride: override } : {}), ...(difficulty ? { difficulty } : {}), ...outcomeFromResponse(resp), ...(readOnly ? { readOnly } : {}), ...(paths ? { paths } : {}), ...(tickets.length ? { tickets } : {}), ...(outputFile ? { outputFile } : {}), source: 'posttooluse' });
    // Advisory: a delegation with no ticket id is ungrounded work — warn, never block (exit 0).
    const brief = firstString(inp.description, inp.task, inp.title, inp.prompt, inp.message) || '';
    if (brief && !ID_CITE_RE.test(brief)) {
      process.stderr.write('delegation cites no ticket — ground it in one if this is real work\n');
    }
    return true;
  } catch (e) {
    checkFault('agent-roster', 'dispatch-row', e);
    return true;
  }
}

// A subagent finished. Append the terminal row keyed by agent_id so readAgents collapses the
// in-flight row to done. We do NOT store the full result text (the roster is an index, not a
// transcript — KIT-D024); just enough to know the work landed and can be collected.
function recordStop(root, p) {
  try {
    const id = firstString(p.agent_id, p.agentId, p.task_id, p.id);
    if (!id) return; // no handle to reconcile against — leave the in-flight row for the stale-age flag
    releaseAgent(id);
    const scope = firstString(p.agent_type, p.agentType);
    const outcome = outcomeFromTranscript(firstString(p.agent_transcript_path, p.agentTranscriptPath));
    const rosterRow = readAgents(root).find((r) => r.id === id) || {};
    reportOrphanShells(root, { ...rosterRow, id, ...outcome }, p);
    const model = rosterRow.model || outcome.resolvedModel;
    updateAgent(root, id, { status: 'done', ...(scope ? { scope } : {}), ...(model ? { model } : {}), ...outcome, source: 'subagentstop' });
    const flag = wasteFlag({ ...rosterRow, id, ...outcome, transcript: firstString(p.agent_transcript_path, p.agentTranscriptPath) });
    if (flag) process.stderr.write(`RETIRE ${agentRef({ ...rosterRow, id, ...outcome })}:${flag}
`);
    appendOutcome(root, outcomeRow({ id, rosterRow, stop: p, outcome }));
  } catch (e) {
    checkFault('agent-roster', 'stop-row', e);
  }
}

// A TaskStop killed a task (KIT-T362). The harness fires no SubagentStop for a kill, so release the claims and holds
// of the stopped task_id (whatever roster holds its row) and close its roster row here; a task with no row (a background
// shell) leaves the roster untouched.
function recordKill(root, p) {
  try {
    const inp = p.tool_input || {};
    const resp = p.tool_response && typeof p.tool_response === 'object' ? p.tool_response : {};
    const id = firstString(inp.task_id, inp.shell_id, resp.task_id);
    if (!id) return;
    releaseAgent(id);
    endAgent(root, id, { status: 'killed', reason: 'taskstop', source: 'taskstop' });
  } catch (e) {
    checkFault('agent-roster', 'kill-row', e);
  }
}

// The stopped agent's background shells that never exited: printed for the orchestrator and kept
// on the roster row so orient shows them until stopped (KIT-T455). Their Bash-tool shell trees are
// ended here when the kill can find them: the subagent is gone and cannot TaskStop them (KIT-T699). A stop that only
// waits for the agent's own running shell is no end, so it reports and ends nothing (KIT-T2015).
function reportOrphanShells(root, row, p) {
  const { id } = row;
  if (waitingTurn(firstString(p.agent_transcript_path, p.agentTranscriptPath))) return;
  const orphans = subagentOrphans(p, root);
  if (!orphans.length) return;
  process.stderr.write(`AGENT ${agentRef(row)} ENDED WITH ${orphans.length} LIVE BACKGROUND TASK(S) (KIT-D115): an agent writes its handoff and ends with nothing running.\n${orphanLines(orphans).join('\n')}\n`);
  updateAgent(root, id, { orphan_shells: orphans.map((o) => o.id) });
  const killed = killOrphanTasks(killable(orphans));
  if (!killed.length) return;
  process.stderr.write(killed.map((k) => `KILLED ORPHAN SHELL: ${k.id} (${k.killed.length} process(es)); its tree is ended`).join('\n') + '\n');
  updateAgent(root, id, { killed_shells: killed.map((k) => k.id) });
}

function isBackground(inp) {
  for (const k of ['run_in_background', 'runInBackground', 'background']) {
    if (inp[k] === true || inp[k] === 'true') return true;
  }
  return false;
}

function firstString(...vals) {
  for (const v of vals) {
    if (typeof v === 'string' && v.trim()) return v.trim();
  }
  return '';
}

function clip(s, n) {
  const one = String(s).replace(/\s+/g, ' ').trim();
  return one.length > n ? one.slice(0, n - 1) + '…' : one;
}
