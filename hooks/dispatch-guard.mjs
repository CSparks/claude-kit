#!/usr/bin/env node
// PreToolUse (Task|Agent) — the dispatch gate. Every check here fires at the ONE choke point
// where a delegation's cost is decided: the moment it is dispatched.
//   dispatch-ladder      (KIT-T151) — the silent fable inherit
//   dispatch-job         (KIT-T419) — no job, or a model off the capability table's row
//   agent-registry-stale (KIT-T431) — WARNS when a plugin agent type post-dates the session start
//   dispatch-escalation  (KIT-T432) — a job dearer than the ticket type's default, no [escalate:]
//   cold-worktree-build  (KIT-T176, KIT-D074) — any worktree dispatch, any project
//   shared-tree-dispatch (KIT-T176, KIT-T1114) — a second writer beside an in-flight one: [paths:] required, refused on overlap only
//   tree-project-dispatch (KIT-T1114) — a [tree:] that is another registered project's checkout, no ticket of that project cited
//   checkout-holder      (KIT-T811, KIT-T1114) — a writer whose [paths:] touch a file another live session changed and has not committed
//   broker-owned-tree    (KIT-T276) — a writer-capable agent into a checkout a broker daemon owns
//   patch-worker-discipline (KIT-T687) — worker cap, required/overlapping [paths:], train rules
//   lessons-checked      (KIT-T690) — rendering/perf/asset/streaming work briefed without citing the framework lessons ledger
//   conformance-named    (KIT-T690) — the same work briefed without naming the framework's conformance test
//   ui-framework-first   (KIT-T583) — UI sizing/layout work briefed to a generic agent in a rapid-game repo
//   seeds-for-critique   (KIT-T1784) — a procedural asset sent for critique or review with fewer than 12 seeds named
//   tests-not-implicit   (KIT-T1186, KIT-D162) — a Cargo-workspace brief that orders routine test runs, no [tests:] reason
//   readonly-orders      (KIT-T1488) — a brief that orders cargo, builds --run, restore-tree or a test run for an agent type that cannot run them
//   dispatch-owed-edit   (KIT-T2192) — WARNS when a brief leaves a file to another session and asks for text meant for it
//   dispatch-writer-env  (KIT-T2180) — WARNS when a brief names a build-writer variable build-wrap does not read
//   dispatch-unattended  (KIT-T1492) — WARNS when a rapid-game brief orders a game run and never names RG_UNATTENDED
//   dispatch-compile-state (KIT-T1510) — WARNS when a Cargo writer brief with another live writer names no compile state to leave
//   brief-grounded       (KIT-T703) — a feature/request brief with no quoted maintainer words, or a variant with no reuses token
//   prior-work-checked   (KIT-T1553) — a build or fix brief into paths holding untracked source files or stashes, no [prior-work-checked:]
//   rulings-checked      (KIT-T938) — a design or plan brief sent while the inbox holds un-triaged notes and cites no search of them
//   framework-checked    (KIT-T1095) — a plan or design brief in a repo that uses a framework, citing no crate of its index
//   handoff-before-replace (KIT-D149) — a dispatch replacing an agent flagged for waste that wrote no handoff (and a warning listing wasteful agents)
// exit 2 = block, 0 = allow. No-ops on unadopted repos; FAIL-OPEN everywhere else.
//
// Every check is independent: it decides on its own escape token, its own ignore-file key, and
// contributes its own message. A dispatch violating two shapes hears about both at once rather
// than paying a round trip per gate.

import { existsSync, readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { payload, gitRoot, adopted, pathExcluded, excludeFooter } from './lib.mjs';
import { isWorktreeIsolation, dispatchTarget, dispatchTargetRoot, rowSharesTree } from './dispatch-target.mjs';
import { declaredReadOnly, ownsWork, readOnlyDispatch, readOnlyRow } from './dispatch-readonly.mjs';
import { ladderRoot } from '../scripts/dispatch-ladder.mjs';
import { STALE_TABLE_CHECK, staleBlock, staleWarning } from './lib/capability-stale.mjs';
import { JOB_CHECK, jobBlock } from './dispatch-job.mjs';
import { ESCALATION_CHECK, escalationBlock } from './dispatch-escalation.mjs';
import { AGENT_LOADED_CHECK, unloadedAgentWarning } from './dispatch-agent-loaded.mjs';
import { BROKER_OWNED_CHECK, blockingLane, brokerOwnedMessage, brokerConfig } from './dispatch-broker.mjs';
import { WORKER_CHECK, overlapOnlyBlocker, workerAdvice, workerBlock, workerPaths } from './dispatch-worker.mjs';
import { queueDispatch } from './lib/queued-dispatch.mjs';
import { sharedTreeBlock } from './dispatch-shared-tree.mjs';
import { liveRosterRows } from './lib/live-roster.mjs';
import { SUPERSEDED_CHECK, supersededCitationWarning } from './dispatch-superseded.mjs';
import { DIFFICULTY_CHECK, difficultyCheck } from './dispatch-difficulty.mjs';
import { TREE_PROJECT_CHECK, treeProjectBlock } from './dispatch-tree-project.mjs';
import { UI_CHECK, uiBlock } from './dispatch-ui.mjs';
import { SEEDS_CHECK, seedsBlock } from './dispatch-seeds.mjs';
import { BACKGROUND_RUN_CHECK, backgroundRunBlock } from './dispatch-background-run.mjs';
import { PATH_RESTORE_CHECK, pathRestoreBlock } from './dispatch-path-restore.mjs';
import { TESTS_CHECK, testsBlock } from './dispatch-tests.mjs';
import { READONLY_ORDERS_CHECK, readOnlyOrdersBlock } from './dispatch-readonly-orders.mjs';
import { UNATTENDED_CHECK, unattendedWarning } from './dispatch-unattended.mjs';
import { stopConditionWarning } from './lib/stop-condition.mjs';
import { WRITER_ENV_CHECK, writerEnvWarning } from './dispatch-writer-env.mjs';
import { OWED_EDIT_CHECK, owedEditWarning } from './dispatch-owed-edit.mjs';
import { COMPILE_STATE_CHECK, compileStateWarning } from './dispatch-compile-state.mjs';
import { HOLDER_CHECK, holderBlock, registerWriter } from './dispatch-holder.mjs';
import { LESSONS_CHECK, lessonsBlock } from './dispatch-lessons.mjs';
import { CONFORMANCE_CHECK, conformanceBlock } from './dispatch-conformance.mjs';
import { BRIEF_CHECK, briefBlock } from './dispatch-brief.mjs';
import { RULINGS_CHECK, rulingsBlock } from './dispatch-rulings.mjs';
import { PRIOR_WORK_CHECK, priorWorkBlock } from './dispatch-prior-work.mjs';
import { FRAMEWORK_CHECK, frameworkBlock } from './dispatch-framework.mjs';
import { DECISIONS_CHECK, decisionsBlock } from './dispatch-decisions.mjs';
import { FIXED_LOOK_CHECK, fixedLookBlock } from './dispatch-fixed-look.mjs';
import { WASTE_CHECK, HANDOFF_CHECK, wasteWarning, handoffBlock, ticketsCited } from './dispatch-context.mjs';
// The session-model resolver lives in model-tag.mjs: the activity line needs the same answer
// (KIT-T179) — one implementation, two consumers, no drift between gate and tag.
import { latestAssistantModel, rowModel, isKnownModel } from './model-tag.mjs';
import { TOKENS } from './lib/gate-tokens.mjs';
import { LADDER_CHECK, COLD_BUILD_CHECK, SHARED_TREE_CHECK } from './lib/gate-protocol.mjs';
import { labelBlockText, labelProblems } from './lib/dispatch-label.mjs';
import { draftLine, saveRefusedDraft } from './lib/refused-draft.mjs';
import { isGateDryRun } from './lib/gate-dry-flag.mjs';
import { checkFault } from './lib/check-fault.mjs';

// The only escapes are the maintainer's own words, quoted (KIT-D074). An agent cannot grant itself
// a worktree or a second writer; an empty token does not count.
const MAINTAINER_PARALLEL = TOKENS.maintainerParallel.pattern;
const MAINTAINER_WORKTREE = TOKENS.maintainerWorktree.pattern;

try {
  const p = await payload();
  const input = p.tool_input || {};
  const root = gitRoot();
  if (!adopted(root)) process.exit(0);
  const prompt = String(input.prompt || input.message || '');

  const blocks = [
    ladderBlock(root, input, prompt, p),
    unlabelledBlock(root, input, p),
    jobCheck(root, input, prompt, p),
    difficultyGate(root, input, prompt, p),
    escalationCheck(root, input, prompt, p),
    staleTableBlock(root, input, prompt, p),
    coldWorktreeBlock(root, input, prompt),
    sharedTreeCheck(root, input, prompt),
    treeProjectCheck(root, input, prompt, p),
    holderBlockFor(root, input, prompt, p),
    brokerOwnedBlock(root, input, prompt),
    workerCheck(root, input, prompt, p),
    lessonsCheck(root, input, prompt, p),
    conformanceCheck(root, input, prompt, p),
    uiCheck(root, input, prompt, p),
    seedsCheck(root, input, prompt, p),
    backgroundRunCheck(root, prompt, p),
    pathRestoreCheck(root, prompt, p),
    testsCheck(root, input, prompt, p),
    readOnlyOrdersCheck(input, prompt, root, p),
    briefCheck(root, input, prompt, p),
    priorWorkCheck(root, input, prompt, p),
    rulingsCheck(root, input, prompt, p),
    frameworkCheck(root, input, prompt, p),
    decisionsCheck(root, input, prompt, p),
    fixedLookCheck(root, input, prompt, p),
    handoffCheck(root, input, prompt, p),
  ].filter(Boolean);
  const superseded = pathExcluded(root, SUPERSEDED_CHECK, root) ? '' : supersededCitationWarning(root, prompt);
  if (superseded) console.error(superseded);
  const unattended = pathExcluded(root, UNATTENDED_CHECK, root) ? '' : unattendedWarning({ root, input, prompt });
  if (unattended) console.error(unattended);
  const compileState = compileStateNote(root, input, prompt);
  if (compileState) console.error(compileState);
  const unbounded = stopConditionWarning(prompt);
  if (unbounded) console.error(unbounded);
  const writerEnv = pathExcluded(root, WRITER_ENV_CHECK, root) ? '' : writerEnvWarning(prompt);
  if (writerEnv) console.error(writerEnv);
  const owedEdit = pathExcluded(root, OWED_EDIT_CHECK, root) ? '' : owedEditWarning(prompt);
  if (owedEdit) console.error(owedEdit);
  if (!blocks.length) {
    registerWriterDispatch(root, input, prompt, p);
    const warning = agentRegistryWarning(root, input, p);
    if (warning) console.error(warning);
    const stale = staleTableWarning(root, p);
    if (stale) console.error(stale);
    const advice = workerAdviceText(root, input, prompt, p);
    if (advice) console.error(advice);
    const waste = pathExcluded(root, WASTE_CHECK, root) ? null : wasteWarning(root);
    if (waste) console.error(waste);
    passBriefNotes([unattended, compileState, unbounded, writerEnv, owedEdit].filter(Boolean));
    process.exit(0);
  }
  const queued = blocks.length === 1 ? queueBehindOverlap(root, input, prompt, p) : null;
  const label = labelCheck(root, input, p);
  const draft = saveRefusedDraft('agent', { description: input.description, prompt, model: input.model, subagent_type: input.subagent_type }, p.tool_use_id);
  console.error([...blocks, ...(label ? [label] : []), ...(queued ? [queued] : []), `${draftLine('agent', draft)} It lists every failing check and a SKELETON of the tags each needs; every requirement and tag form: q gates agent`].join('\n'));
  process.exit(2);
} catch (e) {
  checkFault('dispatch-guard', 'brief', e);
  process.exit(0);
}

// A warning about the brief reaches the model only as additionalContext: the stderr of a call let through is never shown.
function passBriefNotes(notes) {
  if (!notes.length || isGateDryRun()) return;
  const context = `${notes.join('\n')}\nThe agent starts without that line: send it to the agent now (SendMessage) and put it in the next brief.`;
  process.stdout.write(JSON.stringify({ hookSpecificOutput: { hookEventName: 'PreToolUse', additionalContext: context } }));
}

// --- dispatch-ladder (KIT-T151) -------------------------------------------------
// WHY: the capability table (KIT-D080) routes delegations DOWN — the orchestrator names a family on
// every dispatch, and kit agents carry no model of their own. But the Agent tool's default is
// "inherit the session model", so on a fable main thread every model-less delegation silently
// runs on the most expensive family. Lived failure (2026-07-23, groovegrid): five researcher
// delegations inherited fable and burned ~105k subagent tokens before the miss was caught.
//
// BLOCKS exactly the failure mode — the SILENT INHERIT: no model on the call and the latest
// assistant turn in the session transcript is fable. An EXPLICIT model on the call (fable
// included) always passes: a named family is a visible, deliberate choice.
// ALLOWS: any explicit model; indeterminate parent model (cannot prove a fable inherit — fail open).
// ESCAPE: inline [allow-fable: <reason>] in the delegation prompt, or CLAUDE_KIT_ALLOW_FABLE=1
//   (keeps a deliberate model-less fable delegation possible without naming a tier).
function ladderBlock(root, input, prompt, p) {
  if (pathExcluded(root, LADDER_CHECK, root)) return null;
  const escaped =
    TOKENS.allowFable.pattern.test(prompt) ||
    /^(1|true|yes)$/i.test(process.env.CLAUDE_KIT_ALLOW_FABLE || '');
  if (escaped) return null;
  if (input.model) return null; // an explicit model IS the choice — any tier, fable included
  const parent = latestAssistantModel(p.transcript_path);
  if (!/fable/i.test(String(parent || ''))) return null; // cannot prove a fable inherit — fail open

  return [
    'BLOCKED: this delegation would run on fable — no dispatch uses fable (KIT-D230).',
    `  agent: ${label(input)}   cause: no model on the call — inherits the fable session (${parent})`,
    '',
    'The kit capability table (.ai/config.yml dispatch.jobs, KIT-D080) picks a family per job:',
    'coordination, fixes and refactors -> sonnet; plans, big builds, design, assets -> opus; trivial chores -> haiku.',
    'Kit agents carry no model; the call must name one.',
    '',
    "Fix: pass an explicit model on the Agent call — model:'sonnet', 'opus' or 'haiku' (resolve",
    'with: node <kit>/scripts/dispatch-ladder.mjs resolve --job <job>).',
    'To keep a model-less fable inherit: include [allow-fable: <reason>] in the prompt.',
    '',
    excludeFooter(LADDER_CHECK),
  ].join('\n');
}

// --- unlabelled dispatch (KIT-T403) ----------------------------------------------
// The roster row, the activity line and every agent listing print the model first; a dispatch whose
// model cannot be resolved (or names no known family) would be written unlabelled, so it never starts.
function unlabelledBlock(root, input, p) {
  if (!p.tool_input) return null; // unparseable payload — fail open
  if (pathExcluded(root, LADDER_CHECK, root)) return null;
  const model = rowModel(root, input, p);
  if (model && isKnownModel(model)) return null;
  const cause = model ? `unknown model "${model}"` : 'no model on the call and none resolvable from the session';
  return [
    'BLOCKED: this delegation cannot be labelled with a model (KIT-T403).',
    `  agent: ${label(input)}   cause: ${cause}`,
    '',
    'Every agent listing prints [model] first; a dispatch with no resolvable model is refused.',
    "Fix: pass an explicit model on the Agent call — model:'sonnet', 'opus' or 'haiku'",
    '(resolve with: node <kit>/scripts/dispatch-ladder.mjs resolve --job <job>).',
    '',
    excludeFooter(LADDER_CHECK),
  ].join('\n');
}

// --- dispatch-label (KIT-T897) ---------------------------------------------------
// The standalone dispatch-label hook blocks a call that fails this check alone; when this guard blocks for another
// cause it lists these problems too, so one rejection carries every requirement whichever hook's message is shown.
function labelCheck(root, input, p) {
  if (!p.tool_input) return null;
  const problems = labelProblems(root, input, p);
  return problems.length ? labelBlockText(problems) : null;
}

// --- dispatch-job (KIT-T419) ------------------------------------------------------
function jobCheck(root, input, prompt, p) {
  if (!p.tool_input || pathExcluded(root, JOB_CHECK, root)) return null;
  return jobBlock({ root, input, prompt, footer: excludeFooter(JOB_CHECK) });
}

// --- dispatch-difficulty (KIT-T1414, KIT-D170) -------------------------------------
function difficultyGate(root, input, prompt, p) {
  if (!p.tool_input || pathExcluded(root, DIFFICULTY_CHECK, root)) return null;
  const { block, warn } = difficultyCheck({ root, input, prompt, transcriptPath: p.transcript_path || '', footer: excludeFooter(DIFFICULTY_CHECK) });
  if (warn) console.error(warn);
  return block || null;
}

// --- patch-worker-discipline (KIT-T687) ----------------------------------------------
function workerTree(root, input) {
  const tree = dispatchTargetRoot(root, input);
  return { tree, cfg: brokerConfig(tree) };
}

function livePatchWorkers(root, tree) {
  return liveAgents(root, Date.now(), tree).filter((r) => /(?:^|:)patch-worker$/i.test(String(r.scope || '')));
}

function workerCheck(root, input, prompt, p) {
  if (!p.tool_input || pathExcluded(root, WORKER_CHECK, root)) return null;
  const { tree, cfg } = workerTree(root, input);
  return workerBlock({ tree, input, prompt, live: livePatchWorkers(root, tree), cfg, escaped: MAINTAINER_PARALLEL.test(prompt), footer: excludeFooter(WORKER_CHECK) });
}

// A dispatch refused ONLY for overlapping an in-flight worker's [paths:] waits behind it as a durable row (KIT-T828).
function queueBehindOverlap(root, input, prompt, p) {
  if (!p.tool_input || pathExcluded(root, WORKER_CHECK, root)) return null;
  const { tree, cfg } = workerTree(root, input);
  const blocker = overlapOnlyBlocker({ tree, input, prompt, live: livePatchWorkers(root, tree), cfg, escaped: MAINTAINER_PARALLEL.test(prompt) });
  if (!blocker) return null;
  const id = queueDispatch(root, { tickets: ticketsCited(prompt), blockedBy: blocker.id, scope: String(input.subagent_type || ''), brief: prompt });
  return `QUEUED ${id} behind in-flight worker ${blocker.id} (.ai/queued-dispatch.jsonl): the brief is held. When that worker ends, orient lists it as OPEN for the maintainer, who decides whether it runs (KIT-D132).`;
}

function workerAdviceText(root, input, prompt, p) {
  if (!p.tool_input || pathExcluded(root, WORKER_CHECK, root)) return null;
  const { cfg } = workerTree(root, input);
  return workerAdvice({ input, prompt, cfg });
}

// --- lessons-checked (KIT-T690) ---------------------------------------------------------
function lessonsCheck(root, input, prompt, p) {
  if (!p.tool_input || pathExcluded(root, LESSONS_CHECK, root)) return null;
  return lessonsBlock({ root, input, prompt, footer: excludeFooter(LESSONS_CHECK) });
}

// --- conformance-named (KIT-T690) ---------------------------------------------------------
function conformanceCheck(root, input, prompt, p) {
  if (!p.tool_input || pathExcluded(root, CONFORMANCE_CHECK, root)) return null;
  return conformanceBlock({ root, input, prompt, footer: excludeFooter(CONFORMANCE_CHECK) });
}

// --- seeds-for-critique (KIT-T1784) -------------------------------------------------
function seedsCheck(root, input, prompt, p) {
  if (!p.tool_input || pathExcluded(root, SEEDS_CHECK, root)) return null;
  return seedsBlock({ root, input, prompt, footer: excludeFooter(SEEDS_CHECK) });
}

// --- ui-framework-first (KIT-T583) --------------------------------------------------
function uiCheck(root, input, prompt, p) {
  if (!p.tool_input || pathExcluded(root, UI_CHECK, root)) return null;
  return uiBlock({ root, input, prompt, footer: excludeFooter(UI_CHECK) });
}

// --- background-run (KIT-T1161) ---------------------------------------------------
function backgroundRunCheck(root, prompt, p) {
  if (!p.tool_input || pathExcluded(root, BACKGROUND_RUN_CHECK, root)) return null;
  return backgroundRunBlock({ prompt, footer: excludeFooter(BACKGROUND_RUN_CHECK) });
}

// --- path-restore (KIT-T1340) -----------------------------------------------------
function pathRestoreCheck(root, prompt, p) {
  if (!p.tool_input || pathExcluded(root, PATH_RESTORE_CHECK, root)) return null;
  return pathRestoreBlock({ prompt, footer: excludeFooter(PATH_RESTORE_CHECK) });
}

// --- tests-not-implicit (KIT-T1186) -----------------------------------------------
function testsCheck(root, input, prompt, p) {
  if (!p.tool_input || pathExcluded(root, TESTS_CHECK, root)) return null;
  return testsBlock({ root, input, prompt, footer: excludeFooter(TESTS_CHECK) });
}

// --- readonly-orders (KIT-T1488) --------------------------------------------------
function readOnlyOrdersCheck(input, prompt, root, p) {
  if (!p.tool_input || pathExcluded(root, READONLY_ORDERS_CHECK, root)) return null;
  return readOnlyOrdersBlock({ type: label(input), prompt, footer: excludeFooter(READONLY_ORDERS_CHECK) });
}

// --- brief-grounded (KIT-T703) ----------------------------------------------------
function briefCheck(root, input, prompt, p) {
  if (!p.tool_input || pathExcluded(root, BRIEF_CHECK, root)) return null;
  return briefBlock({ root, input, prompt, footer: excludeFooter(BRIEF_CHECK) });
}

// --- prior-work-checked (KIT-T1553) -------------------------------------------------
function priorWorkCheck(root, input, prompt, p) {
  if (!p.tool_input || pathExcluded(root, PRIOR_WORK_CHECK, root)) return null;
  return priorWorkBlock({ root, input, prompt, footer: excludeFooter(PRIOR_WORK_CHECK) });
}

// --- rulings-checked (KIT-T938) -----------------------------------------------------
function rulingsCheck(root, input, prompt, p) {
  if (!p.tool_input || pathExcluded(root, RULINGS_CHECK, root)) return null;
  return rulingsBlock({ root, input, prompt, footer: excludeFooter(RULINGS_CHECK) });
}

// --- brief-decisions (KIT-T1458) ----------------------------------------------------
function decisionsCheck(root, input, prompt, p) {
  if (!p.tool_input || pathExcluded(root, DECISIONS_CHECK, root)) return null;
  return decisionsBlock({ root, input, prompt, footer: excludeFooter(DECISIONS_CHECK) });
}

// --- fixed-look (KIT-D237) ----------------------------------------------------------
function fixedLookCheck(root, input, prompt, p) {
  if (!p.tool_input || pathExcluded(root, FIXED_LOOK_CHECK, root)) return null;
  return fixedLookBlock({ root, input, prompt, footer: excludeFooter(FIXED_LOOK_CHECK) });
}

// --- framework-checked (KIT-T1095) --------------------------------------------------
function frameworkCheck(root, input, prompt, p) {
  if (!p.tool_input || pathExcluded(root, FRAMEWORK_CHECK, root)) return null;
  return frameworkBlock({ root, input, prompt, footer: excludeFooter(FRAMEWORK_CHECK) });
}

// --- handoff-before-replace (KIT-D149) --------------------------------------------
// A read-only dispatch replaces no writer; only a dispatch owning ticket work takes one over.
function handoffCheck(root, input, prompt, p) {
  if (!p.tool_input || pathExcluded(root, HANDOFF_CHECK, root)) return null;
  if (!ownsWork(root, { scope: label(input), readOnly: declaredReadOnly(prompt) })) return null;
  return handoffBlock({ root, prompt, footer: excludeFooter(HANDOFF_CHECK) });
}

// --- agent-registry-stale (KIT-T431) ----------------------------------------------
// Warn-only: the agent type was added to the kit after this session started.
function agentRegistryWarning(root, input, p) {
  if (!p.tool_input || pathExcluded(root, AGENT_LOADED_CHECK, root)) return null;
  const warning = unloadedAgentWarning({ input, transcriptPath: p.transcript_path, kitRoot: ladderRoot() });
  return warning ? `${warning}

${excludeFooter(AGENT_LOADED_CHECK)}` : null;
}

// --- dispatch-escalation (KIT-T432) ---------------------------------------------
function escalationCheck(root, input, prompt, p) {
  if (!p.tool_input || pathExcluded(root, ESCALATION_CHECK, root)) return null;
  return escalationBlock({ root, input, prompt, readOnly: readOnlyDispatch(root, label(input), prompt), footer: excludeFooter(ESCALATION_CHECK) });
}

// --- capability-table-stale (KIT-T339) --------------------------------------------
// Model routing reads only the kit capability table; a table older than dispatch.refresh_days or
// behind a newer known model is guessing. The fix is the research refresh, not an override.
// The weekly reassessment ([model-refresh:], KIT-T1089) is exempt; a table two days from the block warns once per session.
function staleTableBlock(root, input, prompt, p) {
  if (!p.tool_input) return null;
  if (pathExcluded(root, STALE_TABLE_CHECK, root)) return null;
  return staleBlock({ root, input, prompt, footer: excludeFooter(STALE_TABLE_CHECK) });
}

function staleTableWarning(root, p) {
  if (!p.tool_input || pathExcluded(root, STALE_TABLE_CHECK, root)) return null;
  return staleWarning({ root, sessionId: p.session_id });
}

// --- cold-worktree-build (KIT-T176, KIT-D074) -----------------------------------
// Every project keeps ONE checkout on main: a worktree dispatch — isolation:"worktree" or a
// hand-made worktree named in the brief — blocks outright, in any adopted repo. Only the
// maintainer's own request, quoted in the escape token, lifts it.
function coldWorktreeBlock(root, input, prompt) {
  if (!isWorktreeIsolation(input.isolation) && !namesWorktree(prompt)) return null;
  if (MAINTAINER_WORKTREE.test(prompt)) return null;
  if (pathExcluded(root, COLD_BUILD_CHECK, root)) return null;

  return [
    'BLOCKED: worktree / separate-checkout dispatch (KIT-D039, KIT-D074).',
    `  agent: ${label(input)}   root: ${root}`,
    '',
    'Every project uses ONE checkout on main: no worktrees, clones, feature branches or second',
    'work directories. Separate copies duplicate effort, strand work, and in Rust each pays a',
    'cold build (2026-08-04: 30+ min silent; 2026-09-28: an agent moved half-done work into',
    'D:/dev/stiletto-d2 and force-deleted it).',
    '',
    'Fix: drop isolation:"worktree" and run in the main checkout (writers share it by declaring',
    '[paths:]); keep the tree building by testing each step. Only if the maintainer explicitly asked for',
    'a worktree: include [maintainer-asked-worktree: <his words>] in the prompt.',
    '',
    excludeFooter(COLD_BUILD_CHECK),
  ].join('\n');
}

// --- shared-tree-dispatch (KIT-T176, KIT-T1114) ----------------------------------
// Several writers share a checkout; one dispatched beside another declares [paths:] and is refused only on overlap.
// The checkout is the dispatch's `[tree: …]` token, else the session's (KIT-T1103). Read-only dispatches and rows never count.
function sharedTreeCheck(root, input, prompt) {
  if (isWorktreeIsolation(input.isolation)) return null; // not this tree — cold-worktree-build rules on it
  if (MAINTAINER_PARALLEL.test(prompt)) return null;
  if (readOnlyDispatch(root, label(input), prompt)) return null;
  if (pathExcluded(root, SHARED_TREE_CHECK, root)) return null;
  const now = Date.now();
  const { root: tree, source } = dispatchTarget(root, input);
  const writers = liveAgents(root, now, tree).filter((r) => !readOnlyRow(root, r));
  return sharedTreeBlock({ agent: label(input), tree, source, prompt, writers, now, footer: excludeFooter(SHARED_TREE_CHECK) });
}

// --- dispatch-compile-state (KIT-T1510): a warning ---------------------------------
function compileStateNote(root, input, prompt) {
  if (isWorktreeIsolation(input.isolation) || readOnlyDispatch(root, label(input), prompt) || pathExcluded(root, COMPILE_STATE_CHECK, root)) return '';
  const { root: tree } = dispatchTarget(root, input);
  const liveWriters = liveAgents(root, Date.now(), tree).filter((r) => !readOnlyRow(root, r)).length;
  return compileStateWarning({ root, input, prompt, liveWriters });
}

// --- checkout-holder (KIT-T811) ------------------------------------------------
// Another session's live writer in the target checkout (machine-wide registry), which the per-project roster
// above cannot see. An allowed writer dispatch registers the dispatching session as the holder.
function writerDispatch(root, input, prompt) {
  return !isWorktreeIsolation(input.isolation) && !readOnlyDispatch(root, label(input), prompt);
}

// --- tree-project-dispatch (KIT-T1114) -------------------------------------------
function treeProjectCheck(root, input, prompt, p) {
  if (!p.tool_input || pathExcluded(root, TREE_PROJECT_CHECK, root)) return null;
  return treeProjectBlock({ root, input, prompt, readOnly: readOnlyDispatch(root, label(input), prompt), footer: excludeFooter(TREE_PROJECT_CHECK) });
}

function holderBlockFor(root, input, prompt, p) {
  if (!p.tool_input || !p.session_id || MAINTAINER_PARALLEL.test(prompt) || !writerDispatch(root, input, prompt) || pathExcluded(root, HOLDER_CHECK, root)) return null;
  const tree = dispatchTargetRoot(root, input);
  return holderBlock({ tree, session: p.session_id, paths: workerPaths(prompt, tree), footer: excludeFooter(HOLDER_CHECK) });
}

function registerWriterDispatch(root, input, prompt, p) {
  if (!p.tool_input || !p.session_id || !writerDispatch(root, input, prompt)) return;
  registerWriter({ tree: dispatchTargetRoot(root, input), session: p.session_id, label: label(input), origin: root });
}

// --- broker-owned-tree (KIT-T276) ---------------------------------------------
// While a lane's broker daemon holds its lock it is the only writer of that lane's build files:
// writer-capable dispatches to them are blocked, read-only ones (patch-worker included) pass.
function brokerOwnedBlock(root, input, prompt) {
  if (isWorktreeIsolation(input.isolation) || MAINTAINER_PARALLEL.test(prompt)) return null;
  if (readOnlyDispatch(root, label(input), prompt)) return null;
  if (pathExcluded(root, BROKER_OWNED_CHECK, root)) return null;
  const tree = dispatchTargetRoot(root, input);
  const live = blockingLane(prompt, tree);
  return live ? brokerOwnedMessage({ agent: label(input), tree, ...live, footer: excludeFooter(BROKER_OWNED_CHECK) }) : null;
}

// Does the brief name a checkout that is a git WORKTREE? A worktree's .git is a FILE whose
// gitdir points into `<repo>/.git/worktrees/<name>`. A SUBMODULE's .git is a file too, but its
// gitdir points into `.git/modules/` — naming a submodule (every rapid-game brief does) is not
// a worktree dispatch.
function namesWorktree(prompt) {
  try {
    for (const m of String(prompt).matchAll(/(?:[A-Za-z]:[\\/]|\/)[^\s"'`)\],;]+/g)) {
      const marker = join(m[0].replace(/[.,;:!?)\]}"'`]+$/, ''), '.git');
      if (!existsSync(marker) || !statSync(marker).isFile()) continue;
      if (/gitdir:.*[\\/]worktrees[\\/]/i.test(readFileSync(marker, 'utf8'))) return true;
    }
  } catch {
    /* fail open */
  }
  return false;
}

// The roster's live rows (lib/live-roster.mjs) that are genuine COLLEAGUES IN `tree`: landing in this same checkout,
// not off in their own worktree, not aimed at another repo (KIT-T177; the roster is session-scoped, the rule is
// tree-scoped). A row whose agent died with no trace still counts until the live window ages it out; the block message
// names the main thread's `claims --release` to end it.
function liveAgents(root, nowMs, tree) {
  try {
    return liveRosterRows(root, nowMs).filter((r) => rowSharesTree(r, tree));
  } catch {
    return [];
  }
}

function label(input) {
  return String(input.subagent_type || input.agent_type || input.task_name || '').trim() || '(default)';
}
