// The session's HAND-WRITE ledger (KIT-T706): source files a shell call changed, which the pre-write gate never judged.
// commit-gate refuses them. A flag belongs to the call that raised it, which alone may withdraw it; a re-save through Edit
// or Write clears every flag on a file, and so does a tool write confirmed after the flag (KIT-T1257).
// An UNJUDGED call is a call that can write whose tree comparison never ran: the launcher noted it, or its snapshot was left
// with no Post (a failed, denied or ended call). At commit it is compared once and its changes become ordinary flags, unless a
// tool write left the same content; a snapshot younger than any call can run is compared and held without being settled
// (KIT-T1945, KIT-T1948). Machine-local turn state per session, append-only: no call drops another's flags and none is
// evicted. The state file an older hook version wrote is read first. A read or write that fails fails open.
//
//   handWrites(root, sid) -> Set of flagged paths       snapshotSlot(sid, callId) -> a call's snapshot slot
//   addHandWrites(root, sid, rels, now?, owner?)        withdrawHandWrites(root, sid, rels, owner)
//   clearHandWrite(root, sid, rel) -> drop every flag   noteUnjudged(root, sid, { slot, ts })
//   noteCodexAccounted(root, sid, rels, owner)          a label for the refusal's words; it excuses nothing
//   isPostEvent(payload) -> true for the end of a shell call, whether it worked or failed
//   pendingHandWrites(root, sid, paths) -> the paths of `paths` a commit may not carry yet (settles unjudged calls first)
//   holdKinds(root, sid, held) -> Map path -> 'shell' | 'codex' | 'unjudged'
//   holdRemedy({ codex }) -> what to do about a held file, the same words in the block and the commit refusal

import { existsSync } from 'node:fs';
import { join } from 'node:path';
import { unmovedHandWrites } from './identical-renames.mjs';
import { captureIgnore } from './ignore-state.mjs';
import { contentHashOf, handWrittenSources, snapshotDirty } from './shell-snapshot.mjs';
import { isSourcePath } from './shell-source-write.mjs';
import { toolWriteEntries } from './tool-write-ledger.mjs';
import { appendTurnRecord, clearTurnState, readTurnRecords, readTurnSlots, readTurnState } from './turn-state.mjs';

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

export const isPostEvent = (p) => p.hook_event_name === 'PostToolUse' || p.hook_event_name === 'PostToolUseFailure'
  || (p.hook_event_name === undefined && p.tool_response !== undefined);

const legacyRecords = (root, slot) => {
  const state = readTurnState(root, slot) || {};
  return (Array.isArray(state.files) ? state.files : []).map((p) => ({ p, ts: (state.at || {})[p] || 0, o: '' }));
};

// flags: path -> (owner -> { ts, codex, unjudged }) for every path still flagged; ended: the slots of calls the launcher noted.
function ledgerOf(root, sid) {
  const slot = slotOf(sid);
  const flags = new Map();
  const ended = new Set();
  for (const { p, o, ts, op, u } of [...legacyRecords(root, slot), ...readTurnRecords(root, slot)]) {
    if (op === UNJUDGED) ended.add(o);
    else if (op === CLEAR) flags.delete(p);
    else if (op === CODEX) {
      const flag = flags.get(p)?.get(o);
      if (flag) flag.codex = true;
    } else if (op === WITHDRAW) {
      flags.get(p)?.delete(o);
      if (flags.get(p)?.size === 0) flags.delete(p);
    } else flags.set(p, (flags.get(p) || new Map()).set(o, { ts, codex: false, unjudged: Boolean(u) }));
  }
  return { flags, ended };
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

// The source files `call` changed, from its snapshot against the tree now; every source path of `paths` when it cannot be compared.
function changedDuring(root, { state, ts }, paths, now) {
  if (state.failed) return paths.filter((p) => isSourcePath(p));
  try {
    return handWrittenSources(root, state.files || {}, '', state.head || '', { ignoreBefore: state.ignore, canWrite: true, ...now })
      .filter((rel) => !confirmedSince(root, rel, ts));
  } catch {
    return paths.filter((p) => isSourcePath(p));
  }
}

// Every snapshot the session left: `old` are calls nothing can still be running (noted by the launcher, or past RUNNING_CALL_MS).
function leftSnapshots(root, sid, ended) {
  const calls = [...readTurnSlots(root, snapshotSlot(sid, ''))].map(([slot, state]) => ({ slot, state, ts: state.ts || 0 }));
  return {
    old: calls.filter((call) => ended.has(call.slot) || Date.now() - call.ts > RUNNING_CALL_MS),
    young: calls.filter((call) => !ended.has(call.slot) && Date.now() - call.ts <= RUNNING_CALL_MS),
  };
}

// The tree and ignore state now, taken once however many snapshots are compared against it. When git cannot answer, each
// comparison asks for itself and fails alike (changedDuring).
function treeNow(root) {
  try {
    return { after: snapshotDirty(root), captured: captureIgnore(root) };
  } catch {
    return {};
  }
}

// Compares each old unjudged call once: what it changed becomes an ordinary flag of its own, and its snapshot is dropped.
function settleUnjudged(root, sid, old, paths, now) {
  for (const call of old) {
    const changed = changedDuring(root, call, paths, now());
    if (changed.length) append(root, sid, changed.map((p) => ({ p, ts: Date.now(), o: call.slot, u: true })));
    clearTurnState(root, call.slot);
  }
}

/** The paths among `paths` (repo-relative, POSIX) still on disk, not byte-identical git renames and held: flagged with no tool write confirmed since, or changed since a snapshot left with no Post and not confirmed by a tool write. */
export function pendingHandWrites(root, sid, paths) {
  if (!sid) return [];
  const before = ledgerOf(root, sid);
  const { old, young } = leftSnapshots(root, sid, before.ended);
  let tree = null;
  const now = () => (tree ||= treeNow(root));
  settleUnjudged(root, sid, old, paths, now);
  const { flags } = old.length ? ledgerOf(root, sid) : before;
  const present = paths.filter((p) => existsSync(join(root, p)));
  const running = new Set(young.flatMap((call) => changedDuring(root, call, present, now())));
  const flaggedAt = (p) => Math.max(...[...flags.get(p).values()].map((flag) => flag.ts));
  return unmovedHandWrites(root, present.filter((p) => running.has(p) || (flags.has(p) && !confirmedSince(root, p, flaggedAt(p)))));
}

export function holdKinds(root, sid, held) {
  const { flags } = ledgerOf(root, sid);
  return new Map(held.map((p) => {
    const owners = [...(flags.get(p)?.values() || [])];
    if (!owners.length) return [p, UNJUDGED];
    if (owners.every((flag) => flag.codex)) return [p, CODEX];
    return [p, owners.every((flag) => flag.unjudged) ? UNJUDGED : 'shell'];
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
  if (sid && rel && ledgerOf(root, sid).flags.has(rel)) append(root, sid, [{ p: rel, op: CLEAR }]);
}
