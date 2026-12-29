// prune.mjs — which items of a drive go, and their removal (KIT-T2267).
//
//   chooseItems(items, { need, now }) -> [{ ...item, reason: 'limit' }]   in the order they go, until `need` bytes are chosen; none
//     when the drive is within its limits. Compile cache goes before anything a build or a run links: first the sessions of a crate
//     that a newer session of it has superseded, then the other sessions, then the rest. Within each, the least recently used first,
//     and within one day of use test programs before other units. Nothing used in the last RECENT_MS goes. Whole folders are plan.mjs's.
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
const REBUILD_ORDER = [KIND.test, KIND.unit];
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

// The newest session of each crate of each profile; every other session of that crate is superseded.
function newestSessions(items) {
  const newest = new Map();
  const crateOf = (it) => `${it.profile}|${parseName(it.name, INCREMENTAL_HASH)?.crate}`;
  for (const it of items.filter((i) => i.kind === KIND.incremental)) {
    if (!(newest.get(crateOf(it))?.lastUse >= it.lastUse)) newest.set(crateOf(it), it);
  }
  return new Set(newest.values());
}

// The library, test and check builds of a crate keep sessions under one name, so recent use is what tells a live one apart.
const IN_USE_KEEP_MS = 12 * MS_PER_HOUR;

/** What a folder in use can give up: the sessions a newer one of their crate superseded and no build used lately. */
export function supersededSessions(items, now) {
  const current = newestSessions(items);
  return items.filter((it) => it.kind === KIND.incremental && !current.has(it) && now - it.lastUse >= IN_USE_KEEP_MS);
}

const STALE_MS = 24 * MS_PER_HOUR;

/** The compile caches no build used for over a day: what a filling drive gives up before it is past a limit. */
export function staleCaches(items, now) {
  return items.filter((it) => it.kind === KIND.incremental && now - it.lastUse >= STALE_MS);
}

export function chooseItems(items, { need, now = Date.now() }) {
  const age = (it) => now - it.lastUse;
  const days = (it) => Math.floor(age(it) / (HOURS_PER_DAY * MS_PER_HOUR));
  const current = newestSessions(items);
  const tier = (it) => (it.kind !== KIND.incremental ? 2 : current.has(it) ? 1 : 0);
  const order = [...items].filter((it) => age(it) >= RECENT_MS && it.bytes > 0).sort((a, b) =>
    tier(a) - tier(b) || days(b) - days(a) || REBUILD_ORDER.indexOf(a.kind) - REBUILD_ORDER.indexOf(b.kind) || a.lastUse - b.lastUse || a.name.localeCompare(b.name));
  const chosen = [];
  let left = need;
  for (const it of order) {
    if (left <= 0) break;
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
