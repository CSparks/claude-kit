// move-lines-writes.mjs — what a move-lines call wrote is the calling session's, in every repo it touched (KIT-T2152).
// The verb cannot know its caller, so it enters its files in the accepted-writes ledger under MOVE_WRITER; the call's
// hook (shell-writes.mjs) then makes them the caller's: they join its writes and it may discard or delete them.
// It fails closed: a refused deletion costs less than another writer's work. A call is credited only when
//   - the command holds exactly one plainly parsed move,
//   - before the call each file it names was absent, equal to HEAD, or left by the caller's own tool,
//   - each of those files has exactly one ledger entry since, for that very move, all from one run,
//   - that run read the content judged before the call, and the file still holds what the run left.
// Anything else credits none of the files, and a source a move removed is then nobody's removal to claim, however the
// command was spelled.
//
//   beforeMove(command, { start, shell, writer }) -> null | { since, key, named: [{ file, place, hash, own }] }   at PreToolUse
//   settleMove(before) -> [{ file, place, hash }]   the files that become the caller's, with the hash each holds now
//                                                   (MOVE_REMOVED for a removed source), at PostToolUse
//   creditMoveWrites(owned, { session, writer })
//   withheldRemovals(root, since, owned) -> (rel) => true when a move removed `rel` of `root` since `since` and it is not in `owned`

import { existsSync, readFileSync, statSync } from 'node:fs';
import { gitTry } from './exec.mjs';
import { adopted, gitRootOfFile } from './paths.mjs';
import { recordScriptAuthored } from './kit-script-writes.mjs';
import { moveLinesArgs } from './move-lines-call.mjs';
import { isTracked, ledgerRefusal } from './owns-untracked-file.mjs';
import { MOVE_ABSENT, MOVE_REMOVED, hashOf, moveEntries, movedAwayPaths, recordToolWrite } from './tool-writes.mjs';
import { moveKey } from '../../scripts/move-lines/args.mjs';
import { canonicalMove } from '../../scripts/move-lines/guard.mjs';
import { recordSessionPath, recordSubmoduleActivity, repoRelative } from '../turn-writes.mjs';

function placeOf(file) {
  const root = gitRootOfFile(file);
  const rel = root && adopted(root) ? repoRelative(root, file) : '';
  return rel ? { root, rel } : null;
}

const hashAt = (file) => (existsSync(file) ? hashOf(readFileSync(file)) : MOVE_ABSENT);
const atHead = (root, rel) => isTracked(root, rel) && gitTry(['--literal-pathspecs', 'diff', '--quiet', 'HEAD', '--', rel], root).ok;

// The hash is taken before the judgement: content changed between the two then differs from what the move reads.
function judge(file, writer) {
  const place = placeOf(file);
  const hash = hashAt(file);
  const own = Boolean(place) && (hash === MOVE_ABSENT || atHead(place.root, place.rel) || ledgerRefusal(place.root, place.rel, writer) === '');
  return { file, place, hash, own };
}

export function beforeMove(command, { start, shell, writer }) {
  const calls = moveLinesArgs(command, { start, shell }).filter((call) => !call.dryRun);
  if (calls.length !== 1) return null;
  const move = canonicalMove(calls[0]);
  const files = [...new Set([move.source, ...move.specs.map((s) => s.dest)])];
  return { since: Date.now(), key: moveKey(move), named: files.map((file) => judge(file, writer)) };
}

// The one entry that proves this move wrote the file and nothing touched it around that, else null.
function proofOf({ file, place, hash, own }, { since, key }) {
  if (!own) return null;
  const entries = moveEntries(place.root, place.rel, since);
  const [entry] = entries;
  if (entries.length !== 1 || entry.key !== key || entry.from !== hash) return null;
  return hashAt(file) === (entry.h === MOVE_REMOVED ? MOVE_ABSENT : entry.h) ? entry : null;
}

export function settleMove(before) {
  if (!before) return [];
  try {
    const proofs = before.named.map((named) => proofOf(named, before));
    if (proofs.some((proof) => !proof) || new Set(proofs.map((proof) => proof.run)).size !== 1) return [];
    return before.named.map(({ file, place }, i) => ({ file, place, hash: proofs[i].h }));
  } catch {
    return []; // a file that cannot be read proves nothing
  }
}

export function creditMoveWrites(owned, { session, writer }) {
  for (const { file, place, hash } of owned) {
    try {
      recordSessionPath(place.root, place.rel, session);
      recordSubmoduleActivity(place.root, session);
      if (hash === MOVE_REMOVED) continue;
      recordToolWrite(place.root, place.rel, hash, Date.now(), writer);
      recordScriptAuthored(place.root, place.rel, session, statSync(file).mtimeMs);
    } catch { /* vanished or unreadable: not recorded */ }
  }
}

// Compared without case: the file system and git's index may spell one file two ways, and withholding more is safe.
export function withheldRemovals(root, since, owned) {
  const mine = new Set(owned.filter((o) => o.hash === MOVE_REMOVED).map((o) => o.file));
  const withheld = new Set(movedAwayPaths(root, since).map((rel) => rel.toLowerCase()));
  for (const file of mine) withheld.delete(repoRelative(root, file).toLowerCase());
  return (rel) => withheld.has(rel.toLowerCase());
}
