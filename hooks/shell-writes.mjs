#!/usr/bin/env node
// PreToolUse + PostToolUse (Bash|PowerShell) — files a shell call or node script changed count
// as this session's own work in the writes ledger (KIT-T436), so commit-gate's foreign-path
// check (KIT-T407) does not block a session's own `node -e` / sed / script edits.
//
// Pre stamps the call's start time and the tracked paths already removed or moved; Post runs ONE `git status` and records every
// dirty path whose mtime is at/after that stamp, plus every path removed or moved since Pre (`git rm`, `rm`, `git mv`; KIT-T1110,
// KIT-T1433), which is also
// claimed for the writer that ran the call (KIT-T1401). A file changed outside any session call (another session,
// the maintainer's editor) is never stamped and stays foreign. Parallel edits by another session
// DURING this call count as ours unless an Edit or Write tool left that exact content (the accepted-writes
// ledger, KIT-T888): a tool's write is credited by pre-write to the session that made it, never to a shell
// call it overlapped (KIT-T953). A removal or move another session's shell call makes inside this call's window is
// likewise credited to both: git leaves no author and a rename's ctime or index entry changes for either call alike.
// A path another live writer holds a claim on, or a move of one, is never claimed for this call: the holder's claim moves with
// the file and no overlapping call of another agent is credited (lib/shell-claims.mjs, KIT-T1721).
// A file the call's own `>` / `>>` redirect names counts for its repo even when the call ran in another repo (KIT-T1479).
// A file a lone published kit script call is known to write (lib/kit-script-writes.mjs) is the calling session's, in the registered kit checkout too, and no overlapping call of another session owns it (KIT-T2147, KIT-T2148).
// What a move-lines call wrote is the calling session's in every repo it touched (lib/move-lines-writes.mjs, KIT-T2152).
// A repo with no .ai/ keeps only the call's start stamp, so the files a call that adopts it writes are credited too (KIT-T1960).
// A submodule pointer a call's checkout, switch, pull, merge, reset or submodule update moved counts for the session (KIT-T961).
// Fails open on any error; never blocks.

import { statSync } from 'node:fs';
import { join } from 'node:path';
import { payload, git, gitRoot, adopted, readTurnState, writeTurnState } from './lib.mjs';
import { clearTurnState } from './lib/turn-state.mjs';
import { recordSessionPath, recordSubmoduleActivity, repoRelative } from './turn-writes.mjs';
import { movedSubmodulePins, snapshotSubmodulePins } from './lib/submodule-moves.mjs';
import { redirectedFiles } from './lib/redirect-writes.mjs';
import { gitRootOfFile } from './lib/paths.mjs';
import { payloadStartDir } from './lib/shell-cwd.mjs';
import { shellOfTool } from './lib/shell-segments.mjs';
import { contentHashOf } from './lib/shell-snapshot.mjs';
import { toolWriteProves, writerId } from './lib/tool-writes.mjs';
import { subagentId } from './lib/subagent-id.mjs';
import { claimFile } from './lib/checkout-holder.mjs';
import { claimablePaths } from './lib/shell-claims.mjs';
import { kitCheckout, loneKitScript, recordScriptAuthored, scriptWrites } from './lib/kit-script-writes.mjs';
import { beforeMove, creditMoveWrites, settleMove, withheldRemovals } from './lib/move-lines-writes.mjs';

const START_MAX_AGE_MS = 3600000;
const STATUS_ENTRIES_MAX = 5000;
const CLOCK_SLACK_MS = 100;
const MIN_ENTRY_LENGTH = 4;
const sameTree = (a, b) => String(a).replace(/\\/g, '/').replace(/\/+$/, '').toLowerCase() === String(b).replace(/\\/g, '/').replace(/\/+$/, '').toLowerCase();
const slotOf = (sid) => `shellstart-${String(sid).replace(/[^A-Za-z0-9_-]/g, '_')}`;

// Paths from `git status --porcelain=v1 -z`: "XY path\0", with a second "origpath\0" after a rename/copy.
export function dirtyPaths(porcelain) {
  const parts = String(porcelain).split('\0');
  const out = [];
  for (let i = 0; i < parts.length && out.length < STATUS_ENTRIES_MAX; i++) {
    const e = parts[i];
    if (e.length < MIN_ENTRY_LENGTH) continue;
    if (/[RC]/.test(e.slice(0, 2))) i++;
    if (!e.startsWith(' D') && !e.startsWith('D ')) out.push(e.slice(MIN_ENTRY_LENGTH - 1));
  }
  return out;
}

// Tracked paths the porcelain shows removed from the work tree or the index. A removal leaves no mtime, so a call's
// own deletions are the ones absent from the Pre snapshot and present at Post.
export function deletedPaths(porcelain) {
  const parts = String(porcelain).split('\0');
  const out = [];
  for (let i = 0; i < parts.length && out.length < STATUS_ENTRIES_MAX; i++) {
    const e = parts[i];
    if (e.length < MIN_ENTRY_LENGTH) continue;
    if (/[RC]/.test(e.slice(0, 2))) { i++; continue; }
    if (e[0] === 'D' || e[1] === 'D') out.push(e.slice(MIN_ENTRY_LENGTH - 1));
  }
  return out;
}

// Every rename the porcelain shows (`git mv`): the destination and the path it left. A move leaves the file's mtime, so a
// call's own moves are the ones absent from the Pre snapshot and present at Post (KIT-T1433).
export function movedPairs(porcelain) {
  const parts = String(porcelain).split('\0');
  const out = [];
  for (let i = 0; i < parts.length && out.length < STATUS_ENTRIES_MAX; i++) {
    const e = parts[i];
    if (e.length < MIN_ENTRY_LENGTH) continue;
    if (!/[RC]/.test(e.slice(0, 2))) continue;
    out.push({ dest: e.slice(MIN_ENTRY_LENGTH - 1), orig: parts[++i] });
  }
  return out.filter(({ dest, orig }) => dest && orig);
}

export const movedPaths = (porcelain) => movedPairs(porcelain).flatMap(({ dest, orig }) => [dest, orig]);

const changedByMoveOrRemoval = (porcelain) => [...deletedPaths(porcelain), ...movedPaths(porcelain)];
const statusOf = (root) => git(['status', '--porcelain=v1', '-z', '--untracked-files=all'], root);

// A submodule pointer this call moved is the session's own in the superproject (KIT-T961); the call may run inside the
// submodule, where no status of the superproject sees it.
function creditSubmodulePins(p, sid, key, isPost) {
  try {
    const call = { command: String((p.tool_input && p.tool_input.command) || ''), shell: shellOfTool(p.tool_name), cwd: payloadStartDir(p), session: sid, key };
    if (isPost) movedSubmodulePins(call).forEach((subRoot) => recordSubmoduleActivity(subRoot, sid));
    else snapshotSubmodulePins(call);
  } catch { /* the ledger is best-effort */ }
}

try {
  const p = await payload();
  const sid = p.session_id;
  if (!sid) process.exit(0);
  const key = String(p.tool_use_id || 'call');
  const isPost = p.hook_event_name === 'PostToolUse' || (p.hook_event_name === undefined && p.tool_response !== undefined);
  creditSubmodulePins(p, sid, key, isPost);
  const root = gitRoot();
  if (!root) process.exit(0);

  const slot = slotOf(sid);
  const now = Date.now();
  const state = readTurnState(root, slot) || {};
  const starts = Object.fromEntries(Object.entries(state.starts || {}).filter(([, t]) => now - t < START_MAX_AGE_MS));

  const removedBefore = Object.fromEntries(Object.entries(state.removed || {}).filter(([k]) => k in starts));

  // A repo with no .ai/ yet keeps only the call's start stamp: a call that adopts it (init-project) writes
  // .claude-project, AGENTS.md and CLAUDE.md, and Post credits them to the session by that stamp (KIT-T1960).
  if (!adopted(root)) {
    if (isPost) clearTurnState(root, slot);
    else writeTurnState(root, { starts: { ...starts, [key]: now }, removed: removedBefore }, slot);
    process.exit(0);
  }

  const movesBefore = Object.fromEntries(Object.entries(state.moves || {}).filter(([k]) => k in starts));
  const command = String((p.tool_input && p.tool_input.command) || '');
  const caller = writerId(sid, subagentId(p));

  if (!isPost) {
    starts[key] = now;
    removedBefore[key] = changedByMoveOrRemoval(statusOf(root));
    const move = beforeMove(command, { start: payloadStartDir(p), shell: shellOfTool(p.tool_name), writer: caller });
    if (move) movesBefore[key] = move;
    writeTurnState(root, { starts, removed: removedBefore, moves: movesBefore }, slot);
    process.exit(0);
  }

  const startedAt = starts[key] ?? Math.min(now, ...Object.values(starts));
  const status = statusOf(root);
  const alreadyRemoved = new Set(removedBefore[key]);
  const moved = settleMove(movesBefore[key]);
  const withheld = withheldRemovals(root, startedAt, moved);
  const ownRemovals = key in removedBefore ? changedByMoveOrRemoval(status).filter((rel) => !alreadyRemoved.has(rel) && !withheld(rel)) : [];
  const ownMoves = key in removedBefore ? movedPairs(status).filter(({ dest }) => !alreadyRemoved.has(dest)) : [];
  creditMoveWrites(moved, { session: sid, writer: caller });
  delete starts[key];
  delete removedBefore[key];
  delete movesBefore[key];
  writeTurnState(root, { starts, removed: removedBefore, moves: movesBefore }, slot);
  // A call's own removal is also claimed for the writer that made it (KIT-T1401): a `git rm` stays staged in the index every
  // writer shares, and the claim makes another writer's commit that would take it refuse (lib/commit-agent-claims.mjs). A path
  // another live writer holds, or a move of one, is never credited to this call (lib/shell-claims.mjs, KIT-T1721).
  const head = ownRemovals.length ? git(['rev-parse', 'HEAD'], root).trim() : '';
  for (const rel of ownRemovals) recordSessionPath(root, rel, sid);
  for (const rel of claimablePaths({ tree: root, session: sid, agent: subagentId(p), paths: ownRemovals, moves: ownMoves })) {
    claimFile({ tree: root, session: sid, agent: subagentId(p), label: p.agent_type || '', rel, head });
  }
  // A published kit script writes the registered kit checkout, wherever the call ran: its files are the session's, and an
  // overlapping call of another session is not their author (lib/kit-script-writes.mjs, KIT-T2147).
  const script = loneKitScript(command, { start: payloadStartDir(p), shell: shellOfTool(p.tool_name) });
  const creditDirty = (dir, dirStatus, onlyScriptOutputs) => {
    for (const rel of dirtyPaths(dirStatus)) {
      try {
        const authored = Boolean(script) && scriptWrites(script, rel);
        if (onlyScriptOutputs && !authored) continue;
        const mtimeMs = statSync(join(dir, rel)).mtimeMs;
        if (mtimeMs < startedAt - CLOCK_SLACK_MS || toolWriteProves(dir, rel, startedAt, contentHashOf(dir, rel), caller, { ownConfirmed: true })) continue;
        recordSessionPath(dir, rel, sid);
        if (authored) recordScriptAuthored(dir, rel, sid, mtimeMs);
      } catch { /* vanished or unreadable: not recorded */ }
    }
  };
  creditDirty(root, status, false);
  const kit = script ? kitCheckout() : '';
  if (kit && sameTree(kit, root) === false && adopted(kit)) creditDirty(kit, statusOf(kit), true);
  // A redirect names its file: one that landed in another repo than the call ran in is the session's own there (KIT-T1479).
  for (const file of redirectedFiles(command, { start: payloadStartDir(p), shell: shellOfTool(p.tool_name) })) {
    try {
      const fileRoot = gitRootOfFile(file);
      const rel = fileRoot && fileRoot !== root && adopted(fileRoot) ? repoRelative(fileRoot, file) : '';
      const touched = rel && statSync(file).mtimeMs >= startedAt - CLOCK_SLACK_MS;
      if (touched && !toolWriteProves(fileRoot, rel, startedAt, contentHashOf(fileRoot, rel), caller, { ownConfirmed: true })) recordSessionPath(fileRoot, rel, sid);
    } catch { /* vanished or unreadable: not recorded */ }
  }
} catch {
  /* the ledger is best-effort */
}
process.exit(0);
