// The session's HAND-WRITE ledger (KIT-T706): source files a shell call changed, which the pre-write gate never judged.
// commit-gate refuses a commit holding one while any flag on it stands. A flag belongs to the call that raised it, which
// alone may withdraw it; re-saving the file through Edit or Write (which pre-write judges) clears every flag on it. A flag
// also lapses when a tool write confirmed AFTER it left exactly the content on disk: it was raised before that write's
// confirmation arrived (KIT-T1257).
//
// Machine-local turn state, per session, an append-only record file: calls recording at once never drop each other's
// flags, and no flag is evicted by later ones (KIT-T1945). The state file an older hook version wrote is read before the
// records. A read or write that fails fails open.
//
//   handWrites(root, sid) -> Set of flagged paths
//   addHandWrites(root, sid, rels, now?, owner?)  -> flag `rels` for `owner`
//   withdrawHandWrites(root, sid, rels, owner)    -> drop `owner`'s flags on `rels`
//   clearHandWrite(root, sid, rel)                -> drop every flag on `rel`
//   pendingHandWrites(root, sid, paths) -> the flagged paths of `paths` a commit may not carry yet

import { existsSync } from 'node:fs';
import { join } from 'node:path';
import { unmovedHandWrites } from './identical-renames.mjs';
import { contentHashOf } from './shell-snapshot.mjs';
import { toolWriteEntries } from './tool-write-ledger.mjs';
import { appendTurnRecord, readTurnRecords, readTurnState } from './turn-state.mjs';

const slotOf = (sid) => `handwrites-${String(sid).replace(/[^A-Za-z0-9_-]/g, '_')}`;
const WITHDRAW = 'withdraw';
const CLEAR = 'clear';

const legacyRecords = (root, slot) => {
  const state = readTurnState(root, slot) || {};
  return (Array.isArray(state.files) ? state.files : []).map((p) => ({ p, ts: (state.at || {})[p] || 0, o: '' }));
};

// path -> (owner -> the time of that owner's latest flag), for every path still flagged.
function flagsOf(root, sid) {
  const slot = slotOf(sid);
  const flags = new Map();
  for (const { p, o, ts, op } of [...legacyRecords(root, slot), ...readTurnRecords(root, slot)]) {
    if (op === CLEAR) flags.delete(p);
    else if (op === WITHDRAW) {
      flags.get(p)?.delete(o);
      if (flags.get(p)?.size === 0) flags.delete(p);
    } else flags.set(p, (flags.get(p) || new Map()).set(o, ts));
  }
  return flags;
}

const append = (root, sid, records) => records.forEach((record) => appendTurnRecord(root, slotOf(sid), record));

export function handWrites(root, sid) {
  return sid ? new Set(flagsOf(root, sid).keys()) : new Set();
}

// True when a tool write CONFIRMED at or after `flaggedAt` left exactly the file's content on disk, and the same writer's
// pre-write had predicted that content: the pre-write checks judged it, and the flag was raised before the confirmation landed.
function confirmedSince(root, rel, flaggedAt) {
  const hash = flaggedAt ? contentHashOf(root, rel) : '';
  const entries = hash ? toolWriteEntries(root, rel).filter((e) => e.h === hash) : [];
  return entries.some((c) => c.c === true && (c.ts || 0) >= flaggedAt && entries.some((p) => p.c !== true && p.w === c.w));
}

/** The ledgered paths among `paths` (repo-relative, POSIX) still on disk, not byte-identical git renames and not content a tool write confirmed after the latest flag: the files a commit may not carry yet. */
export function pendingHandWrites(root, sid, paths) {
  const flags = sid ? flagsOf(root, sid) : new Map();
  const held = flags.size
    ? paths.filter((p) => flags.has(p) && existsSync(join(root, p)) && !confirmedSince(root, p, Math.max(...flags.get(p).values())))
    : [];
  return unmovedHandWrites(root, held);
}

export function addHandWrites(root, sid, rels, now = Date.now(), owner = '') {
  if (sid) append(root, sid, rels.map((p) => ({ p, ts: now, o: owner })));
}

export function withdrawHandWrites(root, sid, rels, owner) {
  if (sid) append(root, sid, rels.map((p) => ({ p, o: owner, op: WITHDRAW })));
}

export function clearHandWrite(root, sid, rel) {
  if (sid && rel && flagsOf(root, sid).has(rel)) append(root, sid, [{ p: rel, op: CLEAR }]);
}
