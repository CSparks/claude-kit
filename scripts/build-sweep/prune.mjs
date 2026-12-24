// prune.mjs — which items of a drive go, and their removal (KIT-T2267).
//
//   chooseItems(items, { need, now, idleMs }) -> [{ ...item, reason }]   in the order they go
//     Items unused for `idleMs` go whatever the drive holds (reason 'idle'; Infinity turns that off). Then, until `need` bytes are
//     chosen, the least recently used (reason 'limit'). Within one day of use the cheapest to rebuild go first: incremental
//     sessions, test programs, other units, whole folders. Nothing used in the last RECENT_MS goes.
//   treeSize(path)          -> bytes under path, links unfollowed except a followable profile link directly under it (KIT-T2223)
//   touchedSince(path, ms)  -> true when anything anywhere under path was modified at or after ms
//   removeItem(item)        -> true when all of it is gone. Except for a whole folder, whose caller has asked safety.mjs, an item may
//                              only name hash-named entries of its profile's cargo subfolders, reached through no link; anything
//                              else throws before it deletes.

import { lstatSync, readdirSync, rmSync } from 'node:fs';
import { join, relative, sep } from 'node:path';
import { linkedProfile } from './discover.mjs';
import { ARTIFACT_HASH, INCREMENTAL_HASH, parseName } from './generations.mjs';
import { KIND } from './inventory.mjs';

const RM_RETRIES = 2;
const MS_PER_HOUR = 60 * 60 * 1000;
const HOURS_PER_DAY = 24;
export const RECENT_MS = 2 * MS_PER_HOUR;
const REBUILD_ORDER = [KIND.incremental, KIND.test, KIND.unit, KIND.folder];
const CLEARABLE = new Map([
  ['deps', ARTIFACT_HASH], ['examples', ARTIFACT_HASH], ['build', ARTIFACT_HASH], ['.fingerprint', ARTIFACT_HASH], ['incremental', INCREMENTAL_HASH],
]);

const stat = (path) => {
  try {
    return lstatSync(path);
  } catch {
    return null;
  }
};
const entryNames = (dir) => {
  try {
    return readdirSync(dir);
  } catch {
    return [];
  }
};

export function touchedSince(path, cutoffMs) {
  const st = stat(path);
  if (!st) return false;
  if (st.mtimeMs >= cutoffMs) return true;
  return st.isDirectory() && entryNames(path).some((name) => touchedSince(join(path, name), cutoffMs));
}

function walkSize(path) {
  const st = stat(path);
  if (!st || st.isSymbolicLink()) return 0;
  if (!st.isDirectory()) return st.size;
  return entryNames(path).reduce((sum, name) => sum + walkSize(join(path, name)), 0);
}

export function treeSize(path) {
  return entryNames(path).reduce((sum, name) => {
    const real = linkedProfile(join(path, name));
    return real ? sum + walkSize(real) : sum;
  }, walkSize(path));
}

export function chooseItems(items, { need = 0, now = Date.now(), idleMs = Infinity } = {}) {
  const age = (it) => now - it.lastUse;
  const days = (it) => Math.floor(age(it) / (HOURS_PER_DAY * MS_PER_HOUR));
  const order = [...items].filter((it) => age(it) >= RECENT_MS).sort((a, b) =>
    days(b) - days(a) || REBUILD_ORDER.indexOf(a.kind) - REBUILD_ORDER.indexOf(b.kind) || a.lastUse - b.lastUse || a.name.localeCompare(b.name));
  const chosen = order.filter((it) => age(it) >= idleMs).map((it) => ({ ...it, reason: 'idle' }));
  let left = need - chosen.reduce((sum, it) => sum + it.bytes, 0);
  for (const it of order) {
    if (left <= 0) break;
    if (age(it) >= idleMs || it.bytes <= 0) continue;
    chosen.push({ ...it, reason: 'limit' });
    left -= it.bytes;
  }
  return chosen;
}

function assertClearable(profile, path) {
  const [folder, name, ...deeper] = relative(profile, path).split(sep);
  const pattern = CLEARABLE.get(folder);
  const linked = stat(path)?.isSymbolicLink() || stat(join(profile, folder))?.isSymbolicLink();
  if (!pattern || !name || deeper.length || !parseName(name, pattern) || linked) throw new Error(`build-sweep: refused to delete ${path}: not a cargo artifact of ${profile}`);
}

export function removeItem(item) {
  if (item.kind !== KIND.folder) for (const path of item.paths) assertClearable(item.profile, path);
  for (const path of item.paths) {
    try {
      rmSync(path, { recursive: true, force: true, maxRetries: RM_RETRIES });
    } catch {
      return false;
    }
  }
  return true;
}
