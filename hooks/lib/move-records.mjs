// move-records.mjs — what each run of move-lines did, kept per session (KIT-T2152). The verb writes a record for every
// file it wrote or removed, at the moment it acts; the hooks read them and credit nothing else.
//
//   record: { ts, root, rel, from, wrote, by }
//     from, wrote  the hash of the content read and left (null: no file)
//     by           who may claim the file: ANY_WRITER, a list of this session's writer ids whose writes account for what
//                  was read, or null for nobody
//   recordMoves(session, records)
//   sessionMoves(session) -> the records, oldest first

import { appendTurnRecord, readTurnRecords } from './turn-state.mjs';

export const ANY_WRITER = 'any';
const SLOT = 'moves';
const keyOf = (session) => `session-${session}`;

export function recordMoves(session, records) {
  if (session) for (const record of records) appendTurnRecord(keyOf(session), SLOT, record);
}

export const sessionMoves = (session) => (session ? readTurnRecords(keyOf(session), SLOT) : []);
