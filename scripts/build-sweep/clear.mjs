// clear.mjs — delete chosen items, one profile folder at a time, with nothing building in it (KIT-T2267).
//
//   clearItems(chosen, { live, lock, usedNow, deadline? }) -> { removed, bytes, failed, blocked: Map folder dir -> reason, done: [item] }
//     live({ holdsOnly }) -> { processes, holds }   read again for every folder, before every item (the holds) and every RESCAN_MS
//     lock(path)          -> { release() } | null   cargo's own lock on a profile folder (profile-lock.mjs), held while it is cleared
//     usedNow(profile)    -> Map item key -> item, read under the lock: an item used or gone since it was chosen stays, and what is
//                            deleted is what the item holds now
//     deadline            a time after which no further item is started
//   itemKey(item) -> its name within the profile
//   sparedByPrograms(folder, processes) -> (item) => boolean   true for an item a program running out of the folder needs: its own
//                                                               file, and every shared library
//
// A folder whose lock cannot be had, or that a build enters meanwhile, is left as it is and named in `blocked`. A build of the same
// folder that starts while the lock is held waits in cargo; its budget hold ends the clearing after the current item.
//
// Items marked `between` are compile cache of a folder in use, which only cargo reads, and only under its lock: having the lock is
// proof that no compile is reading them. The lock goes back after `lockHoldMs`, so a build that arrives waits no longer.

import { comparable, inUse, programsIn } from './guard.mjs';
import { KIND, newestOf } from './inventory.mjs';
import { removeItem, touchedSince } from './prune.mjs';

const RESCAN_MS = 30000;
export const LOCK_HOLD_MS = 15000;
const SHARED_LIBRARY = /\.(dll|so|dylib)$/i;
const NO_LOCK = 'cargo holds its lock, or the lock could not be taken';

export const itemKey = (item) => `${item.kind}/${item.name}`;

export function sparedByPrograms(folder, processes) {
  const running = new Set(programsIn(folder, processes).map(comparable));
  const known = (item, path) => [path, path.replace(item.profile, item.owner.real)].some((p) => running.has(comparable(p)));
  return (item) => running.size > 0 && item.paths.some((p) => SHARED_LIBRARY.test(p) || known(item, p));
}

async function clearProfile(profile, items, { live, lock, usedNow, deadline, tally }) {
  const { folder } = profile;
  let state = live();
  let scannedAt = Date.now();
  const busy = inUse(folder, state);
  if (busy) return busy;
  const held = await lock(profile.path);
  if (!held) return NO_LOCK;
  try {
    const used = usedNow(profile);
    for (const item of items) {
      if (Date.now() > deadline) return null;
      if (Date.now() - scannedAt > RESCAN_MS) {
        state = live();
        scannedAt = Date.now();
      } else state = { ...state, holds: live({ holdsOnly: true }).holds };
      const entered = inUse(folder, state);
      if (entered) return entered;
      const present = used.get(itemKey(item));
      if (!(present?.lastUse <= item.lastUse) || sparedByPrograms(folder, state.processes)(present)) continue;
      tally({ ...present, reason: item.reason }, removeItem(present));
    }
    return null;
  } finally {
    await held.release();
  }
}

// Each session is checked by its own folder, not by reading the profile, so the lock is held for the deleting alone.
async function clearBetween(profile, items, { lock, deadline, lockHoldMs, tally }) {
  const held = await lock(profile.path);
  if (!held) return NO_LOCK;
  try {
    const until = Math.min(deadline, Date.now() + lockHoldMs);
    for (const item of items) {
      if (Date.now() > until) return 'its lock was given back to the builds; the next clearing carries on';
      if (newestOf(item.paths[0]) <= item.lastUse) tally(item, removeItem(item));
    }
    return null;
  } finally {
    await held.release();
  }
}

// A whole folder nobody used for weeks: having had each lock proves no cargo is in it. They are given back before the delete,
// because Windows keeps a locked file.
async function clearFolder(item, { live, lock, tally }) {
  const state = live();
  const busy = inUse(item.folder, state) || (programsIn(item.folder, state.processes).length ? 'a program is running out of it' : null);
  if (busy) return busy;
  for (const profile of item.folder.profiles) {
    const held = await lock(profile.path);
    if (!held) return NO_LOCK;
    await held.release();
  }
  if (touchedSince(item.paths[0], item.idleSince) || item.folder.wholeBlocker()) return 'it changed since it was judged idle';
  tally(item, removeItem(item));
  return null;
}

export async function clearItems(chosen, { live, lock, usedNow, deadline = Infinity, lockHoldMs = LOCK_HOLD_MS }) {
  const result = { removed: 0, bytes: 0, failed: 0, blocked: new Map(), done: [] };
  const tally = (item, gone) => {
    if (!gone) {
      result.failed += 1;
      return;
    }
    result.removed += 1;
    result.bytes += item.bytes;
    result.done.push(item);
  };
  const context = { live, lock, usedNow, deadline, lockHoldMs, tally };
  const byProfile = Map.groupBy(chosen.filter((it) => it.kind !== KIND.folder), (it) => it.owner);
  for (const item of chosen.filter((it) => it.kind === KIND.folder)) {
    if (Date.now() > deadline) break;
    const reason = await clearFolder(item, context);
    if (reason) result.blocked.set(item.folder.dir, reason);
  }
  for (const [profile, items] of byProfile) {
    if (Date.now() > deadline) break;
    const reason = await (items[0].between ? clearBetween : clearProfile)(profile, items, context);
    if (reason) result.blocked.set(profile.folder.dir, reason);
  }
  return result;
}
