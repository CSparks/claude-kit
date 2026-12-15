// The session's HAND-WRITE ledger (KIT-T706): source files a shell call changed, which the pre-write gate never judged.
// commit-gate refuses them. A flag belongs to the call that raised it, which alone may withdraw it; a re-save through Edit
// or Write clears every flag on a file, and so does a tool write confirmed after the flag (KIT-T1257). An UNJUDGED call is
// a call that can write whose tree comparison never finished: the launcher noted it, or its snapshot was left behind with no
// Post and no call can still be running (KIT-T1945, KIT-T1948). What changed since its snapshot is held the same way.
// Machine-local turn state per session, append-only: no call drops another's flags and none is evicted. The state file an
// older hook version wrote is read first. A read or write that fails fails open.
//
//   handWrites(root, sid) -> Set of flagged paths       snapshotSlot(sid, callId) -> a call's snapshot slot
//   addHandWrites(root, sid, rels, now?, owner?)        withdrawHandWrites(root, sid, rels, owner)
//   clearHandWrite(root, sid, rel) -> drop every flag   noteUnjudged(root, sid, { slot, ts })
//   noteCodexAccounted(root, sid, rels, owner)          a label for the refusal's words; it excuses nothing
//   pendingHandWrites(root, sid, paths) -> the paths of `paths` a commit may not carry yet
//   holdKinds(root, sid, held) -> Map path -> 'shell' | 'codex' | 'unjudged'
//   holdRemedy({ codex }) -> what to do about a held file, the same words in the block and the commit refusal

import { existsSync } from 'node:fs';
import { join } from 'node:path';
import { unmovedHandWrites } from './identical-renames.mjs';
import { contentHashOf, handWrittenSources } from './shell-snapshot.mjs';
import { isSourcePath } from './shell-source-write.mjs';
import { toolWriteEntries } from './tool-write-ledger.mjs';
import { appendTurnRecord, readTurnRecords, readTurnSlots, readTurnState } from './turn-state.mjs';

// The longest a foreground shell call runs (ten minutes) and a minute more: a snapshot younger than that may belong to a call still running.
const RUNNING_CALL_MS = 11 * 60 * 1000;

const slotOf = (sid) => `handwrites-${String(sid).replace(/[^A-Za-z0-9_-]/g, '_')}`;
const WITHDRAW = 'withdraw';
const CLEAR = 'clear';
const CODEX = 'codex';
const UNJUDGED = 'unjudged';

const REMEDY = 'To commit a listed file, re-save it through Edit or Write first: until then a commit holding it is refused.';
const CODEX_REMEDY = 'A file a Codex session wrote that is no part of your work stays as it is: leave it out, and commit your own paths by name (git commit -- <path> ...).';

export const holdRemedy = ({ codex = false } = {}) => (codex ? [REMEDY, CODEX_REMEDY] : [REMEDY]);

export const snapshotSlot = (sid, callId) => `hwsnap-${String(sid).replace(/[^A-Za-z0-9_-]/g, '_')}-${String(callId).replace(/[^A-Za-z0-9_-]/g, '_')}`;

const legacyRecords = (root, slot) => {
  const state = readTurnState(root, slot) || {};
  return (Array.isArray(state.files) ? state.files : []).map((p) => ({ p, ts: (state.at || {})[p] || 0, o: '' }));
};

// flags: path -> (owner -> { ts, codex }) for every path still flagged; unjudged: the calls the launcher noted; clears: path -> when
// a re-save last cleared it.
function ledgerOf(root, sid) {
  const slot = slotOf(sid);
  const flags = new Map();
  const unjudged = [];
  const clears = new Map();
  for (const { p, o, ts, op } of [...legacyRecords(root, slot), ...readTurnRecords(root, slot)]) {
    if (op === UNJUDGED) unjudged.push({ slot: o, ts });
    else if (op === CLEAR) {
      flags.delete(p);
      clears.set(p, ts || 0);
    } else if (op === CODEX) {
      const flag = flags.get(p)?.get(o);
      if (flag) flag.codex = true;
    } else if (op === WITHDRAW) {
      flags.get(p)?.delete(o);
      if (flags.get(p)?.size === 0) flags.delete(p);
    } else flags.set(p, (flags.get(p) || new Map()).set(o, { ts, codex: false }));
  }
  return { flags, unjudged, clears };
}

// The unjudged calls: those the launcher noted, and every snapshot left behind that no running call can still own.
function unjudgedCalls(root, sid, noted) {
  const known = new Set(noted.map((call) => call.slot));
  const left = [...readTurnSlots(root, snapshotSlot(sid, ''))]
    .filter(([slot, state]) => !known.has(slot) && Date.now() - (state.ts || 0) > RUNNING_CALL_MS)
    .map(([slot, state]) => ({ slot, ts: state.ts || 0 }));
  return [...noted, ...left];
}

const append = (root, sid, records) => records.forEach((record) => appendTurnRecord(root, slotOf(sid), record));

export function handWrites(root, sid) {
  return sid ? new Set(ledgerOf(root, sid).flags.keys()) : new Set();
}

// True when a tool write CONFIRMED at or after `flaggedAt` left exactly the file's content on disk, and the same writer's
// pre-write had predicted that content: the pre-write checks judged it, and the flag was raised before the confirmation landed.
function confirmedSince(root, rel, flaggedAt) {
  const hash = flaggedAt ? contentHashOf(root, rel) : '';
  const entries = hash ? toolWriteEntries(root, rel).filter((e) => e.h === hash) : [];
  return entries.some((c) => c.c === true && (c.ts || 0) >= flaggedAt && entries.some((p) => p.c !== true && p.w === c.w));
}

// The comparison the check never finished, as a test of one path. With no snapshot to compare, every source file counts.
function changedDuring(root, { slot }) {
  const before = readTurnState(root, slot);
  if (!before || before.failed) return isSourcePath;
  try {
    const changed = new Set(handWrittenSources(root, before.files || {}, '', before.head || '', { ignoreBefore: before.ignore, canWrite: true }));
    return (rel) => changed.has(rel);
  } catch {
    return isSourcePath;
  }
}

function unjudgedPaths(root, calls, clears, paths) {
  const held = new Set();
  for (const call of calls) {
    const changed = changedDuring(root, call);
    paths.filter((p) => (clears.get(p) ?? -1) < call.ts && changed(p) && !confirmedSince(root, p, call.ts)).forEach((p) => held.add(p));
  }
  return held;
}

/** The paths among `paths` (repo-relative, POSIX) still on disk, not byte-identical git renames and held: flagged with no tool write confirmed since, or changed during an unjudged call. */
export function pendingHandWrites(root, sid, paths) {
  if (!sid) return [];
  const { flags, unjudged, clears } = ledgerOf(root, sid);
  const calls = unjudgedCalls(root, sid, unjudged);
  if (!flags.size && !calls.length) return [];
  const present = paths.filter((p) => existsSync(join(root, p)));
  const unchecked = unjudgedPaths(root, calls, clears, present);
  const flaggedAt = (p) => Math.max(...[...flags.get(p).values()].map((flag) => flag.ts));
  return unmovedHandWrites(root, present.filter((p) => unchecked.has(p) || (flags.has(p) && !confirmedSince(root, p, flaggedAt(p)))));
}

export function holdKinds(root, sid, held) {
  const { flags } = ledgerOf(root, sid);
  return new Map(held.map((p) => {
    if (!flags.has(p)) return [p, UNJUDGED];
    return [p, [...flags.get(p).values()].every((flag) => flag.codex) ? CODEX : 'shell'];
  }));
}

export function addHandWrites(root, sid, rels, now = Date.now(), owner = '') {
  if (sid) append(root, sid, rels.map((p) => ({ p, ts: now, o: owner })));
}

export function withdrawHandWrites(root, sid, rels, owner) {
  if (sid) append(root, sid, rels.map((p) => ({ p, o: owner, op: WITHDRAW })));
}

export function noteCodexAccounted(root, sid, rels, owner) {
  if (sid) append(root, sid, rels.map((p) => ({ p, o: owner, op: CODEX })));
}

export function noteUnjudged(root, sid, { slot, ts }) {
  if (sid) append(root, sid, [{ o: slot, ts, op: UNJUDGED }]);
}

export function clearHandWrite(root, sid, rel) {
  if (!sid || !rel) return;
  const { flags, unjudged } = ledgerOf(root, sid);
  if (flags.has(rel) || unjudgedCalls(root, sid, unjudged).length) append(root, sid, [{ p: rel, op: CLEAR, ts: Date.now() }]);
}
