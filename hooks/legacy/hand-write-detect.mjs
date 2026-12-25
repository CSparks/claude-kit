#!/usr/bin/env node
// PreToolUse + PostToolUse (Bash|PowerShell) — catches a hand write of source by its EFFECT (KIT-T706,
// KIT-D117). Pre snapshots the repo's dirty files, ignore state and HEAD (a HEAD move, as a broker landing makes, is no write of the call); Post diffs the snapshot. A hand-authored source file the
// call created, changed or deleted joins the session's hand-write ledger, and commit-gate refuses it until
// Edit or Write re-saves it (pre-write judges length, comments and literals there). The call's command is
// never parsed to find the write, only to rule it out: a command that cannot write source (a generator, a build or
// test runner, a kit verb, a reader, no redirect into a source file; lib/inert-command.mjs, KIT-T1001) owns no changed
// file, and so is a file whose content an Edit or Write of any session left during the call, or whose last save is any
// recorded Edit or Write (the accepted-writes ledger, tool-write-record.mjs): another writer's edit, judged by
// pre-write, never the call's (KIT-T888, KIT-T2212).
// A file holding another writer's predicted content whose confirmation has not landed yet waits for it (lib/settle-writes.mjs, KIT-T1010).
// A Codex session writes outside these hooks: a change its logged patches wholly account for is not reported, and a patch it is
// still applying is waited for (lib/codex-writes.mjs, KIT-T735). That record only silences the block: the file stays ledgered,
// so the commit is still refused (KIT-T1945).
// A file git put back (content equal to HEAD, a blob a reachable commit holds for that path or an earlier Edit's content, in a call that runs git) is no write either
// (lib/restored-content.mjs, KIT-T982), and so is a byte-identical git rename (lib/identical-renames.mjs, KIT-T991), and so is a
// file git put back to its latest confirmed Edit or Write content, by this call or another writer during it (KIT-T1736).
// A snapshot that cannot be taken (git status fails in an adopted repo) is a check that could not complete: Post exits 2 and says so
// (KIT-T1271). Check-id source-shell-write. Post exits 2 to show the message. No-ops on unadopted repos; any other error fails open.
// Ended at its time limit the check refuses: compat-run speaks for it (lib/hand-write-timeout.mjs, KIT-T1945). Pre takes a snapshot
// only of a call that can write (KIT-T1948); a snapshot left with no Post is an unjudged call (lib/hand-writes.mjs).

import { payload, gitRoot, adopted, excludeFooter, pathExcluded } from '../lib.mjs';
import { clearTurnState, readTurnState, stateDir, writeTurnState } from '../lib/turn-state.mjs';
import { isGateDryRun } from '../lib/gate-dry-flag.mjs';
import { snapshotDirty, handWrittenSources, headOf, contentHashOf } from '../lib/shell-snapshot.mjs';
import { ignoreSnapshot } from '../lib/ignore-state.mjs';
import { addHandWrites, holdRemedy, isPostEvent, noteCodexAccounted, snapshotSlot, withdrawHandWrites } from '../lib/hand-writes.mjs';
import { hookLimitMs } from '../lib/hook-limits.mjs';
import { lastSaveWasToolWrite, toolWriteProves, writerId } from '../lib/tool-writes.mjs';
import { restoredSources, restoresLastToolWrite } from './lib/restored-content.mjs';
import { hasPendingPrediction, settleOwned, settleMsFromEnv } from './lib/settle-writes.mjs';
import { CODEX_POLL_MS, CODEX_SETTLE_MAX_MS, codexAccounts, codexBusy } from './lib/codex-writes.mjs';
import { unmovedHandWrites } from '../lib/identical-renames.mjs';
import { subagentId } from '../lib/subagent-id.mjs';
import { isInertCommand } from '../lib/inert-command.mjs';
import { shellOfTool } from '../lib/shell-segments.mjs';
import { checkFault } from '../lib/check-fault.mjs';

const CHECK = 'source-shell-write';
const SHOWN_MAX = 10;
// The longest a blame waits for the record of the save it is about.
const LATE_RECORD_MS = 6000;
// One deadline for every wait of the hook: its launcher ends it at its time limit and fails open (hook-limits.mjs). What is
// left after the waits pays for the checks and the report.
const REPORT_RESERVE_MS = 4000;
const LIMIT_MS = hookLimitMs('hand-write-detect.mjs');
const DEADLINE = Date.now() + LIMIT_MS - Math.min(REPORT_RESERVE_MS, LIMIT_MS / 2);
const left = (wantedMs) => Math.max(0, Math.min(wantedMs, DEADLINE - Date.now()));
// A snapshot git could not take names no file: the check refuses what it cannot judge (KIT-T1271).
function couldNotComplete(reason) {
  process.stderr.write(`
HAND WRITE CHECK: this shell call could not be checked for hand-written source (check-id ${CHECK}): ${reason}
  The check could not complete, and a check that cannot complete refuses. Look at the working tree (git status), then re-run the
  call; a source file it changed by hand must be re-saved through Edit or Write.
${excludeFooter(CHECK)}`);
  process.exit(2);
}

try {
  const p = await payload();
  const sid = p.session_id;
  const root = gitRoot();
  if (!sid || !adopted(root)) process.exit(0);
  const slot = snapshotSlot(sid, p.tool_use_id || 'call');
  const isPost = isPostEvent(p);

  if (!isPost) {
    // A call that cannot write source takes no snapshot, so no tree scan sits in front of a reader, a kit verb or a build.
    if (isInertCommand(String((p.tool_input && p.tool_input.command) || ''), { root, shell: shellOfTool(p.tool_name) })) process.exit(0);
    let snapshot;
    try {
      snapshot = { files: snapshotDirty(root), ignore: ignoreSnapshot(root), head: headOf(root), ts: Date.now(), canWrite: true };
    } catch (e) {
      snapshot = { failed: String((e && e.message) || e), ts: Date.now(), canWrite: true };
    }
    writeTurnState(root, snapshot, slot);
    if (!isGateDryRun() && !readTurnState(root, slot)) couldNotComplete(`its snapshot cannot be kept: the turn state folder (${stateDir()}) is missing, a link, or another user's`);
    process.exit(0);
  }

  // The snapshot stays until the comparison is over: a launcher that ends the hook before then holds the call as unjudged.
  const before = readTurnState(root, slot);
  if (!before) process.exit(0);
  const command = String((p.tool_input && p.tool_input.command) || '');
  if (before.failed) {
    clearTurnState(root, slot);
    if (isInertCommand(command, { root, shell: shellOfTool(p.tool_name) })) process.exit(0);
    couldNotComplete(before.failed);
  }
  const since = before.ts || Date.now();
  const caller = writerId(sid, subagentId(p));
  const toolWrote = (rel) => toolWriteProves(root, rel, since, contentHashOf(root, rel), caller, { ownConfirmed: true });
  const awaitsConfirmation = (rel) => hasPendingPrediction(root, rel, contentHashOf(root, rel), since);
  let candidates;
  try {
    candidates = handWrittenSources(root, before.files || {}, command, before.head || '', { shell: shellOfTool(p.tool_name), ignoreBefore: before.ignore })
      .filter((rel) => !pathExcluded(root, CHECK, rel));
  } catch (e) {
    couldNotComplete(String((e && e.message) || e));
  }
  // Ledgered before any wait: a hook ended at its time limit leaves every file it had not cleared refused at commit. The
  // flags are this call's own, so a call running beside it can withdraw none of them, nor this one theirs.
  const owner = `${slot}:${process.pid}`;
  addHandWrites(root, sid, candidates, Date.now(), owner);
  clearTurnState(root, slot);
  const unowned = await settleOwned(candidates, { pending: awaitsConfirmation, proven: toolWrote, maxMs: left(settleMsFromEnv()) });
  const restored = restoredSources(root, unowned, command, { session: sid });
  const hand = unmovedHandWrites(root, unowned.filter((rel) => !restored.has(rel) && !restoresLastToolWrite(root, rel) && !lastSaveWasToolWrite(root, rel)));
  withdrawHandWrites(root, sid, candidates.filter((rel) => !hand.includes(rel)), owner);
  // A Codex record lies where this call could have written it, so it silences the block and leaves the file ledgered.
  const codexWrote = (rel) => codexAccounts(root, rel, { sinceMs: since, signature: (before.files || {})[rel], head: before.head || '' });
  const unaccounted = await settleOwned(hand, {
    pending: () => codexBusy(root, since), proven: codexWrote, pollMs: CODEX_POLL_MS, maxMs: left(Math.min(settleMsFromEnv(), CODEX_SETTLE_MAX_MS)),
  });
  noteCodexAccounted(root, sid, hand.filter((rel) => !unaccounted.includes(rel)), owner);
  // A writer's recorder can land seconds after the file, with no prediction to say it is coming (KIT-T2212). A file
  // with a prediction has had its wait.
  const written = await settleOwned(unaccounted, {
    pending: (rel) => !awaitsConfirmation(rel),proven: (rel) => lastSaveWasToolWrite(root, rel), maxMs: left(Math.min(settleMsFromEnv(), LATE_RECORD_MS)),
  });
  withdrawHandWrites(root, sid, unaccounted.filter((rel) => !written.includes(rel)), owner);
  if (written.length) {
    // Flagged again at the report, so a confirmation that arrived during the waits lapses nothing.
    addHandWrites(root, sid, written, Date.now(), owner);
    const shown = written.slice(0, SHOWN_MAX);
    const codex = codexBusy(root, since);
    process.stderr.write(`
HAND WRITE: this shell call changed source by hand (check-id ${CHECK}, KIT-T706):
${shown.map((f) => `  ${f}`).join('\n')}${written.length > shown.length ? `\n  +${written.length - shown.length} more` : ''}${codex ? '\n  A Codex session is writing in this checkout: a listed file this call did not write is its file.' : ''}
  Source changes through Edit and Write, where the pre-write gate checks file length, comment prose and literals.
${holdRemedy({ codex }).map((line) => `  ${line}`).join('\n')}
  Generated output a tool writes (cargo, a formatter, a codegen) is not a hand write: run the tool.
${excludeFooter(CHECK)}`);
    process.exit(2);
  }
} catch (e) {
  checkFault('hand-write-detect', CHECK, e);
}
process.exit(0);
