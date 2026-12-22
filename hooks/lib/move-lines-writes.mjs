// move-lines-writes.mjs — what a move-lines call wrote is the calling session's, in every repo it touched (KIT-T2152).
// The verb cannot know its caller, so it enters its files in the accepted-writes ledger under MOVE_WRITER; the call's
// hook (shell-writes.mjs) then makes them the caller's: they join its writes and it may discard or delete them. Only a
// move that starts from content no other writer has an uncommitted part in is credited: before the call each file was
// absent, equal to HEAD, or left by the caller's own tool, AND the move read exactly the content judged then (or what an
// earlier move of the same call left). One file of the call failing that credits none of the call's files.
//
//   beforeMove(command, { start, shell, writer }) -> null | { since, named: [{ file, hash, own }], removing: [path] }   at PreToolUse
//     named     every source and destination: the hash before the call (MOVE_ABSENT for none) and whether it is the caller's to own
//     removing  the sources on disk that --remove-empty may delete
//   settleMove(before) -> { owned: [{ file, place, hash }], withheld: [path] }   at PostToolUse
//     owned     the files that become the caller's, with the hash each holds now (MOVE_REMOVED for a removed source)
//     withheld  the removed or removable sources whose removal is not the caller's to claim
//   creditMoveWrites(settled, { session, writer })
//   withheldRels(settled, root) -> Set of the withheld sources as repo-relative paths of `root`

import { existsSync, readFileSync, statSync } from 'node:fs';
import { gitTry } from './exec.mjs';
import { adopted, gitRootOfFile } from './paths.mjs';
import { recordScriptAuthored } from './kit-script-writes.mjs';
import { moveLinesArgs } from './move-lines-call.mjs';
import { isTracked, ledgerRefusal } from './owns-untracked-file.mjs';
import { MOVE_ABSENT, MOVE_REMOVED, hashOf, moveEntries, recordToolWrite } from './tool-writes.mjs';
import { recordSessionPath, recordSubmoduleActivity, repoRelative } from '../turn-writes.mjs';

function placeOf(file) {
  const root = gitRootOfFile(file);
  const rel = root && adopted(root) ? repoRelative(root, file) : '';
  return rel ? { root, rel } : null;
}

const hashAt = (file) => (existsSync(file) ? hashOf(readFileSync(file)) : MOVE_ABSENT);
const atHead = (root, rel) => isTracked(root, rel) && gitTry(['--literal-pathspecs', 'diff', '--quiet', 'HEAD', '--', rel], root).ok;

function noOthersWork(file, writer) {
  if (!existsSync(file)) return true;
  const place = placeOf(file);
  return Boolean(place) && (atHead(place.root, place.rel) || ledgerRefusal(place.root, place.rel, writer) === '');
}

export function beforeMove(command, { start, shell, writer }) {
  const calls = moveLinesArgs(command, { start, shell }).filter((call) => !call.dryRun);
  if (!calls.length) return null;
  const files = [...new Set(calls.flatMap((call) => [call.source, ...call.specs.map((s) => s.dest)]))];
  return {
    since: Date.now(),
    // The hash is taken before the judgement: content changed between the two then differs from what the move reads.
    named: files.map((file) => ({ file, hash: hashAt(file), own: noOthersWork(file, writer) })),
    removing: calls.filter((call) => call.removeEmpty && existsSync(call.source)).map((call) => call.source),
  };
}

// The hash the call's moves left in one named file: each read what was judged before the call or what the one before it
// wrote. '' when the verb did not write it; null when it read, or the file now holds, anything else.
function leftByMoves({ file, hash }, place, since) {
  const entries = moveEntries(place.root, place.rel, since);
  if (!entries.length) return hashAt(file) === hash ? '' : null;
  let held = hash;
  for (const entry of entries) {
    if (entry.from !== held) return null;
    held = entry.h;
  }
  return hashAt(file) === (held === MOVE_REMOVED ? MOVE_ABSENT : held) ? held : null;
}

export function settleMove(before) {
  if (!before) return { owned: [], withheld: [] };
  let owned = [];
  try {
    const judged = before.named.map((named) => {
      const place = named.own ? placeOf(named.file) : null;
      return { file: named.file, place, hash: place ? leftByMoves(named, place, before.since) : null };
    });
    if (judged.every((j) => j.hash !== null)) owned = judged.filter((j) => j.hash);
  } catch {
    owned = []; // a file that cannot be read proves nothing
  }
  return { owned, withheld: before.removing.filter((file) => !owned.some((o) => o.file === file)) };
}

export const withheldRels = (settled, root) => new Set(settled.withheld.map((file) => repoRelative(root, file)));

export function creditMoveWrites({ owned }, { session, writer }) {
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
