// survey.mjs — every build folder of this machine and what each profile holds (KIT-T2267).
//
//   walkFolders(roots, { excluded?, deadline? }) -> true when every folder was walked   finds the build folders under the roots and
//                                         remembers them (ledger.mjs); slow on a hard drive, so only the nightly run and a first run
//                                         walk. The folders walked longest ago go first, so a walk the deadline ends is carried on.
//   walkState(roots, { excluded? }) -> { at, pieces, never, oldest }   when each folder was last walked; `never` counts those that were not
//   folders({ roots, holds, excluded?, only? }) -> [Folder]   the remembered folders (or `only` these) that still are build folders
//     Folder = { build, dir, project, repo, paths, hold, verified, wholeBlocker(), profiles: [Profile] }
//       hold            the hold-list entry that covers it, or null
//       verified        a cargo build folder by its signature (discover.mjs); any other is measured, never cleared
//       wholeBlocker()  why it may not be deleted whole, or null
//     Profile = { path, real, drive, folder }   a profile folder; `drive` is the one its files are on
//   measure(profile, { level?, now?, deadline? }) -> { total, at, newest?, foreign?, kept?: { count, bytes }, items?, stale?, fresh? }
//     Reading one profile folder takes up to a minute on a hard drive, so `level` says how much must be known:
//       READ.known   the ledger's record as it is
//       READ.total   its size: the ledger's while nothing was built into it since, or it was read minutes ago
//       READ.items   its items as last recorded, however old (plan.mjs says why that is safe)
//       READ.fresh   the folder itself, whatever the deadline
//     After `deadline` nothing is read: the record comes back with `stale` when it is out of date.
//     newest  the last use of anything in it;  foreign  it holds something cargo did not provably make;  kept  how much of that
//   projectOf(dir, roots) -> name

import { existsSync, realpathSync } from 'node:fs';
import { basename, dirname, join, relative, sep } from 'node:path';
import { buildDirAt, findBuildDirs, walkable } from './discover.mjs';
import { driveOf } from './drives.mjs';
import { within } from './guard.mjs';
import { heldBy } from './holds.mjs';
import { inventory, profileState } from './inventory.mjs';
import { accessTimesWork } from './last-use.mjs';
import { forgetFolder, knownFolders, patchDrive, readDrive, readItems, readMeasure, readNote, readSizes, rememberFolder, writeMeasure, writeNote } from './ledger.mjs';
import { wholeDirBlocker } from './safety.mjs';

const MS_PER_DAY = 24 * 60 * 60 * 1000;
const PROBE_FRESH_MS = 7 * MS_PER_DAY;
const MEASURE_AGAIN_MS = 10 * 60 * 1000;
const WALKED = 'walked';

const flatten = (b, parent = null) => [{ b, parent }, ...b.lanes.flatMap((l) => flatten(l, b))];
const isExcluded = (dir, excluded) => excluded.some((e) => within(dir, e));

// A root that is a project or a build folder is walked in one piece, any other one by one through the folders in it.
const piecesOf = (root) => (existsSync(join(root, '.git')) || buildDirAt(root) ? [root] : walkable(root));

export function walkState(roots, { excluded = [] } = {}) {
  const at = readNote(WALKED) || {};
  const pieces = roots.filter((r) => existsSync(r)).flatMap(piecesOf).filter((d) => !isExcluded(d, excluded));
  const times = pieces.map((dir) => at[dir]).filter(Boolean);
  return { at, pieces, never: pieces.length - times.length, oldest: times.length ? Math.min(...times) : null };
}

export function walkFolders(roots, { excluded = [], deadline = Infinity } = {}) {
  const { at, pieces } = walkState(roots, { excluded });
  const walked = {};
  for (const piece of [...pieces].sort((a, b) => (at[a] || 0) - (at[b] || 0))) {
    if (Date.now() > deadline) break;
    for (const { dir } of findBuildDirs(piece, (d) => isExcluded(d, excluded))) rememberFolder(dir);
    walked[piece] = Date.now();
  }
  writeNote(WALKED, Object.fromEntries(Object.entries({ ...at, ...walked }).filter(([dir]) => existsSync(dir))));
  return pieces.every((p) => walked[p]);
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

export const READ = { known: 'known', total: 'total', items: 'items', fresh: 'fresh' };

const ownedBy = (profile, items) => items?.map((it) => ({ ...it, profile: profile.path, owner: profile }));

export function measure(profile, { level = READ.total, now = Date.now(), deadline = Infinity } = {}) {
  const known = readMeasure(profile.path);
  const recorded = { at: 0, total: 0, ...known };
  if (level === READ.known) return recorded;
  const state = profileState(profile.path);
  const current = known && (known.state === state || now - known.at < MEASURE_AGAIN_MS);
  if (level === READ.total && current) return recorded;
  const items = level === READ.items ? ownedBy(profile, readItems(profile.path)) : undefined;
  if (items || (level !== READ.fresh && Date.now() > deadline)) return { ...recorded, items, stale: !current };
  const accessTimes = accessTimesOn(profile, now);
  const read = inventory(profile.path, { accessTimes: accessTimes !== false, sizes: readSizes(profile.path) });
  const strange = read.kept.filter((k) => !k.cargo);
  const { folder, drive } = profile;
  const record = {
    folder: folder.dir, project: folder.project, drive: drive.id, total: read.total, state, at: now, held: Boolean(folder.hold), foreign: strange.length > 0,
    kept: { count: strange.length, bytes: strange.reduce((n, k) => n + k.bytes, 0) },
    newest: accessTimes === null ? now : read.items.reduce((n, it) => Math.max(n, it.lastUse), 0),
  };
  writeMeasure(profile.path, { ...record, sizes: read.sizes, items: accessTimes === null ? null : read.items });
  return { ...record, items: accessTimes === null ? [] : ownedBy(profile, read.items), fresh: true };
}
