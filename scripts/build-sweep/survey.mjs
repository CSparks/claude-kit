// survey.mjs — every build folder of this machine and what each profile holds (KIT-T2267).
//
//   walkFolders(roots, { excluded? }) -> count   finds the build folders under the roots and remembers them (ledger.mjs); slow on a
//                                         hard drive, so only the nightly run and a first run walk
//   folders({ roots, holds, excluded?, only? }) -> [Folder]   the remembered folders (or `only` these) that still are build folders
//     Folder = { build, dir, project, repo, paths, hold, verified, wholeBlocker(), profiles: [Profile] }
//       hold            the hold-list entry that covers it, or null
//       verified        a cargo build folder by its signature (discover.mjs); any other is measured, never cleared
//       wholeBlocker()  why it may not be deleted whole, or null
//     Profile = { path, real, drive, folder }   a profile folder; `drive` is the one its files are on
//   measure(profile, { fresh?, now? }) -> { total, items?, kept? }   from the ledger while nothing was built into the profile since
//                                         or it was read minutes ago (reading one takes up to a minute on a hard drive); `fresh` reads the folder, which is the only way to have `items`
//   projectOf(dir, roots) -> name

import { existsSync, realpathSync } from 'node:fs';
import { basename, dirname, join, relative, sep } from 'node:path';
import { buildDirAt, findBuildDirs } from './discover.mjs';
import { driveOf } from './drives.mjs';
import { within } from './guard.mjs';
import { heldBy } from './holds.mjs';
import { inventory, profileState } from './inventory.mjs';
import { accessTimesWork } from './last-use.mjs';
import { forgetFolder, knownFolders, patchDrive, readDrive, readMeasure, rememberFolder, writeMeasure } from './ledger.mjs';
import { wholeDirBlocker } from './safety.mjs';

const MS_PER_DAY = 24 * 60 * 60 * 1000;
const PROBE_FRESH_MS = 7 * MS_PER_DAY;
const MEASURE_AGAIN_MS = 10 * 60 * 1000;

const flatten = (b, parent = null) => [{ b, parent }, ...b.lanes.flatMap((l) => flatten(l, b))];
const isExcluded = (dir, excluded) => excluded.some((e) => within(dir, e));

export function walkFolders(roots, { excluded = [] } = {}) {
  let count = 0;
  for (const root of roots.filter((r) => existsSync(r))) {
    for (const { dir } of findBuildDirs(root, (d) => isExcluded(d, excluded))) {
      rememberFolder(dir);
      count += 1;
    }
  }
  return count;
}

export function projectOf(dir, roots) {
  const root = roots.find((r) => within(dir, r));
  const [first, ...rest] = root ? relative(root, dir).split(sep) : [];
  if (rest.length && !existsSync(join(root, '.git'))) return { name: first, path: join(root, first) };
  return { name: basename(root && rest.length ? root : dirname(dir)), path: root && rest.length ? root : dirname(dir) };
}

function describe({ b, parent }, { roots, holds }) {
  const project = projectOf(b.dir, roots);
  const folder = { build: b, dir: b.dir, project: project.name, repo: project.path, hold: heldBy(b.dir, holds), verified: b.cargo };
  folder.wholeBlocker = () => wholeDirBlocker(b, project.path, parent);
  folder.profiles = b.profiles.map((path) => ({ path, real: realpathSync.native(path), drive: driveOf(path), folder })).filter((p) => p.drive);
  folder.paths = [...new Set([b.dir, realpathSync.native(b.dir), ...folder.profiles.flatMap((p) => [p.path, p.real])])];
  return folder;
}

export function folders({ roots, holds, excluded = [], only = null }) {
  const found = [];
  const seen = new Set();
  for (const dir of only || knownFolders()) {
    if (isExcluded(dir, excluded)) continue;
    const build = existsSync(dir) ? buildDirAt(dir) : null;
    if (!build) {
      forgetFolder(dir);
      continue;
    }
    for (const entry of flatten(build)) {
      if (seen.has(entry.b.dir)) continue;
      seen.add(entry.b.dir);
      found.push(describe(entry, { roots, holds }));
    }
  }
  return found;
}

// Probed once a week per drive, in a folder the sweep may write to. null = it could not be tried, so no last use is known.
function accessTimesOn(profile, now) {
  const known = readDrive(profile.drive.id);
  if (known.accessTimes !== undefined && now - known.probedAt < PROBE_FRESH_MS) return known.accessTimes;
  if (profile.folder.hold || !profile.folder.verified) return known.accessTimes ?? true;
  const accessTimes = accessTimesWork(profile.path);
  if (accessTimes !== null) patchDrive(profile.drive.id, { accessTimes, probedAt: now });
  return accessTimes;
}

export function measure(profile, { fresh = false, now = Date.now() } = {}) {
  const state = profileState(profile.path);
  const known = readMeasure(profile.path);
  if (!fresh && known && (known.state === state || now - known.at < MEASURE_AGAIN_MS)) return { total: known.total };
  const accessTimes = accessTimesOn(profile, now);
  const { items: all, total, kept, sizes } = inventory(profile.path, { accessTimes: accessTimes !== false, sizes: known?.sizes });
  const items = accessTimes === null ? [] : all;
  const { folder, drive } = profile;
  writeMeasure(profile.path, { folder: folder.dir, project: folder.project, drive: drive.id, total, state, at: now, held: Boolean(folder.hold), sizes });
  return { total, kept, items: items.map((it) => ({ ...it, profile: profile.path, owner: profile })) };
}
