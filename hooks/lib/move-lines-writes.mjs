// move-lines-writes.mjs — what a move-lines call wrote is the calling session's, in every repo it touched (KIT-T2152).
// The verb cannot know its caller, so it enters its files in the accepted-writes ledger under MOVE_WRITER; the call's
// hook (shell-writes.mjs) then makes them the caller's. Every file the verb wrote joins the session's writes. The caller
// also OWNS a file (it may discard or delete it) only when the call started from content no other writer had an
// uncommitted part in: the file was absent, equal to HEAD, or left by the caller's own tool.
//
//   beforeMove(command, { start, shell, writer }) -> null | { named: [path], owned: [path], sources: [path] }   at PreToolUse
//     named    every source and destination of the call's moves
//     owned    the named files that may become the caller's: none of a call whose source is not its own to discard
//     sources  the sources on disk that --remove-empty may delete
//   creditMoveWrites(before, { session, writer, since })   at PostToolUse

import { existsSync, readFileSync, statSync } from 'node:fs';
import { gitTry } from './exec.mjs';
import { adopted, gitRootOfFile } from './paths.mjs';
import { recordScriptAuthored } from './kit-script-writes.mjs';
import { moveLinesArgs } from './move-lines-call.mjs';
import { isTracked, ledgerRefusal } from './owns-untracked-file.mjs';
import { hashOf, moveWrote, recordToolWrite } from './tool-writes.mjs';
import { recordSessionPath, recordSubmoduleActivity, repoRelative } from '../turn-writes.mjs';

function placeOf(file) {
  const root = gitRootOfFile(file);
  const rel = root && adopted(root) ? repoRelative(root, file) : '';
  return rel ? { root, rel } : null;
}

const atHead = (root, rel) => isTracked(root, rel) && gitTry(['--literal-pathspecs', 'diff', '--quiet', 'HEAD', '--', rel], root).ok;

function noOthersWork(file, writer) {
  if (!existsSync(file)) return true;
  const place = placeOf(file);
  return Boolean(place) && (atHead(place.root, place.rel) || ledgerRefusal(place.root, place.rel, writer) === '');
}

export function beforeMove(command, { start, shell, writer }) {
  const calls = moveLinesArgs(command, { start, shell }).filter((call) => !call.dryRun);
  if (!calls.length) return null;
  const clean = calls.every((call) => noOthersWork(call.source, writer));
  const named = [...new Set(calls.flatMap((call) => [call.source, ...call.specs.map((s) => s.dest)]))];
  return {
    named,
    owned: clean ? named.filter((file) => noOthersWork(file, writer)) : [],
    sources: calls.filter((call) => call.removeEmpty && existsSync(call.source)).map((call) => call.source),
  };
}

function credit({ root, rel }, session) {
  recordSessionPath(root, rel, session);
  recordSubmoduleActivity(root, session);
}

export function creditMoveWrites(before, { session, writer, since }) {
  if (!before) return;
  for (const file of before.named) {
    try {
      const place = placeOf(file);
      if (!place) continue;
      if (!existsSync(file)) {
        if (before.sources.includes(file)) credit(place, session);
        continue;
      }
      const hash = hashOf(readFileSync(file));
      if (!moveWrote(place.root, place.rel, hash, since)) continue;
      credit(place, session);
      if (!before.owned.includes(file)) continue;
      recordToolWrite(place.root, place.rel, hash, Date.now(), writer);
      recordScriptAuthored(place.root, place.rel, session, statSync(file).mtimeMs);
    } catch { /* vanished or unreadable: not recorded */ }
  }
}
