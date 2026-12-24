// prune.mjs — plan and apply the removal of dead cargo generations (KIT-T636).
//
//   planProfile(profileDir) -> [{ path, bytes }]  older generations in deps/, .fingerprint/, build/, incremental/; a deps/ or
//                              .fingerprint/ entry is a generation of its cargo unit (package and target, read off .fingerprint/
//                              by hash), so two packages' same-named test targets, or one package's lib and tests, never stand
//                              in for each other (KIT-T1689). In a linked profile dir a folder that is itself a link is skipped.
//   treeSize(path)           -> bytes under path, links unfollowed except a followable profile link directly under it (KIT-T2223)
//   touchedSince(path, ms)  -> true when anything anywhere under path was modified at or after ms
//   removeAll(items, dryRun) -> { count, bytes, failed }   fs.rm recursive; a locked path is counted, not fatal

import { lstatSync, readdirSync, rmSync } from 'node:fs';
import { join } from 'node:path';
import { linkedProfile } from './discover.mjs';
import { ARTIFACT_HASH, INCREMENTAL_HASH, parseName, staleItems, staleUnits } from './generations.mjs';

const RM_RETRIES = 2;
const DEPS = 'deps';
const FINGERPRINT = '.fingerprint';
// The folders whose generations are judged per cargo unit; build/ and incremental/ keep the by-name judgement.
const UNIT_KEYED = new Set([DEPS, FINGERPRINT]);
const SUBDIRS = [
  { name: DEPS, hash: ARTIFACT_HASH },
  { name: FINGERPRINT, hash: ARTIFACT_HASH },
  { name: 'build', hash: ARTIFACT_HASH },
  { name: 'incremental', hash: INCREMENTAL_HASH },
];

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

/** Newest mtime of `path` and what lies `depth` levels below it. */
function newestWithin(path, depth) {
  const st = stat(path);
  if (!st) return 0;
  let newest = st.mtimeMs;
  if (depth > 0 && st.isDirectory()) {
    for (const name of entryNames(path)) newest = Math.max(newest, newestWithin(join(path, name), depth - 1));
  }
  return newest;
}

/** True when `path` or anything beneath it (the whole tree, symlinks unfollowed) has an mtime at or after `cutoffMs`. */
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

// The cargo unit of each artifact hash, `<package>::<unit>`, read off `.fingerprint/<package>-<hash>/`, whose fingerprint file
// names the unit (`lib-x`, `test-lib-x`, `test-integration-test-frame`, `build-script-build`) (KIT-T1689). Two packages' test
// targets may share a name (`frame`, `road_ends`), and one package has several units; only the unit tells generations apart.
const NOT_UNIT = /^dep-|\.json$|^invoked\.timestamp$|^output/;
function unitsByHash(profile) {
  const byHash = new Map();
  const dir = join(profile, '.fingerprint');
  for (const name of entryNames(dir)) {
    const parsed = parseName(name, ARTIFACT_HASH);
    const unit = parsed && entryNames(join(dir, name)).find((f) => !NOT_UNIT.test(f));
    if (unit) byHash.set(parsed.hash, `${parsed.crate}::${unit}`);
  }
  return byHash;
}

function listGenerations(dir, hashPattern, units = null) {
  const items = [];
  for (const name of entryNames(dir)) {
    const named = parseName(name, hashPattern);
    if (!named) continue;
    const unit = units && units.get(named.hash);
    const parsed = { ...named, crate: unit || named.crate, bare: named.crate, mapped: Boolean(unit) };
    const path = join(dir, name);
    const st = stat(path);
    if (!st) continue;
    const mtimeMs = st.isDirectory() ? newestWithin(path, 1) : st.mtimeMs;
    items.push({ ...parsed, path, mtimeMs, size: st.isDirectory() ? null : st.size });
  }
  return items;
}

export function planProfile(profile) {
  const plan = [];
  const units = unitsByHash(profile);
  const linked = stat(profile)?.isSymbolicLink();
  for (const { name, hash } of SUBDIRS) {
    if (linked && stat(join(profile, name))?.isSymbolicLink()) continue;
    const byUnit = UNIT_KEYED.has(name);
    const items = listGenerations(join(profile, name), hash, byUnit ? units : null);
    for (const it of byUnit ? staleUnits(items) : staleItems(items)) {
      plan.push({ path: it.path, bytes: it.size ?? treeSize(it.path) });
    }
  }
  return plan;
}

export function removeAll(items, dryRun) {
  const result = { count: 0, bytes: 0, failed: 0 };
  for (const { path, bytes } of items) {
    if (!dryRun) {
      try {
        rmSync(path, { recursive: true, force: true, maxRetries: RM_RETRIES });
      } catch {
        result.failed += 1;
        continue;
      }
    }
    result.count += 1;
    result.bytes += bytes;
  }
  return result;
}
