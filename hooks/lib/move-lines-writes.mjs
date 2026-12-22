// move-lines-writes.mjs — the hook side of move-lines credit (KIT-T2152). The verb judges, as it acts, who may claim
// each file it writes or removes, and records it (move-records.mjs); the call's hook (shell-writes.mjs) credits exactly
// those records and infers nothing. No record, no credit: a lost or redirected ledger fails closed.
//
//   runsMoveLines(command) -> true when the command line holds a move-lines call, plain, wrapped or badly quoted
//   creditMoveRecords({ session, writer, since })   the records of this session since `since` that `writer` may claim,
//                                                   for files that still hold what the verb left

import { existsSync, readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { recordScriptAuthored } from './kit-script-writes.mjs';
import { ANY_WRITER, sessionMoves } from './move-records.mjs';
import { adopted } from './paths.mjs';
import { hashOf, recordToolWrite, sameWriterId } from './tool-writes.mjs';
import { recordSessionPath, recordSubmoduleActivity } from '../turn-writes.mjs';

// The verb's name followed, on the same line, by a range spec: `move-lines <source> 1-9=<dest>`.
const MOVE_CALL = /(?<![\w.-])move-lines(?:\.mjs|\.cmd)?["']?\s[^\n]*\d=\S/;

export const runsMoveLines = (command) => MOVE_CALL.test(String(command || ''));

const mayClaim = (by, writer) => by === ANY_WRITER || Boolean(by?.some((other) => sameWriterId(other, writer)));
const holds = (file, wrote) => (existsSync(file) ? hashOf(readFileSync(file)) : null) === wrote;

export function creditMoveRecords({ session, writer, since }) {
  for (const { ts, root, rel, wrote, by } of sessionMoves(session)) {
    try {
      const file = join(root, rel);
      if (ts < since || !adopted(root) || !mayClaim(by, writer) || !holds(file, wrote)) continue;
      recordSessionPath(root, rel, session);
      recordSubmoduleActivity(root, session);
      if (wrote === null) continue;
      recordToolWrite(root, rel, wrote, Date.now(), writer);
      recordScriptAuthored(root, rel, session, statSync(file).mtimeMs);
    } catch { /* vanished or unreadable: not recorded */ }
  }
}
