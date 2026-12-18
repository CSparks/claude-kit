// landing-record.mjs — what the land-patch verb (scripts/land-patch.mjs, KIT-T2069) tells the write gates about the files it wrote.
// The verb lands content that was authored and judged before it was backed up, so the hand-write check must not blame the shell
// call that ran it; and the writer who ran it owns the landed files like any file it edited, so its stop is told to check the
// crates they sit in. A CLI cannot see which agent called it, so the verb leaves a landing record and the PostToolUse hook of the
// call, which knows the agent, claims it.
//
//   LAND_WRITER                                    the ledger writer of the verb: it exempts the call from hand-write blame
//   recordLanding(root, { unit, files, now? })     ledger entries for each { p, h } and one landing record naming the unit
//   claimLandings(root, command, writer, now?)     -> [{ p, h }] attributed to `writer`: the unclaimed records of a `land-patch` call
//                                                    whose command names the unit and that are younger than CLAIM_WINDOW_MS

import { randomBytes } from 'node:crypto';
import { appendTurnRecord, readTurnRecords } from './turn-state.mjs';
import { recordToolWrite } from './tool-writes.mjs';

export const LAND_WRITER = 'land-patch|';
export const LAND_VERB = /(?:^|[\s;&|(])land-patch(?:\.mjs)?(?=\s)/;
const SLOT = 'landpatch';
const CLAIM_WINDOW_MS = 10 * 60 * 1000;
const ID_BYTES = 6;

export function recordLanding(root, { unit, files, now = Date.now() }) {
  if (!files.length) return;
  files.forEach(({ p, h }) => recordToolWrite(root, p, h, now, LAND_WRITER));
  appendTurnRecord(root, SLOT, { id: randomBytes(ID_BYTES).toString('hex'), unit, files, ts: now });
}

export function claimLandings(root, command, writer, now = Date.now()) {
  if (!writer || !LAND_VERB.test(String(command || ''))) return [];
  const records = readTurnRecords(root, SLOT);
  const claimed = new Set(records.filter((r) => r.claim).map((r) => r.claim));
  const mine = records.filter((r) => r.id && !claimed.has(r.id) && now - r.ts <= CLAIM_WINDOW_MS && String(command).includes(r.unit));
  mine.forEach((r) => {
    r.files.forEach(({ p, h }) => recordToolWrite(root, p, h, r.ts, writer));
    appendTurnRecord(root, SLOT, { claim: r.id, w: writer, ts: now });
  });
  return mine.flatMap((r) => r.files);
}
