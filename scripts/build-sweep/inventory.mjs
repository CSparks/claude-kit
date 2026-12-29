// inventory.mjs — what one cargo profile folder holds: what may be cleared, its size and its last use (KIT-T2267).
//
//   inventory(profile, { accessTimes, sizes? }) -> { items, total, kept, sizes }
//     items  [{ kind, name, paths, bytes, lastUse }]   bytes = what deleting the item frees
//       kind 'incremental'  one crate's rustc sessions, `incremental/<crate>-<hash>`
//            'test'         a test, bench or example program
//            'unit'         any other compiled unit: a library, a build script and its output, a program
//       A unit's paths are every `-<hash>` file of deps/ and examples/ and the `-<hash>` folder of build/, its `.fingerprint` folder
//       last: cargo rebuilds a unit whose files are missing, and a unit whose files could not all go keeps the record that names it.
//     total  bytes of the whole profile folder, a file with several links counted once
//     kept   [{ name, bytes, cargo }]   what is never cleared as an item: everything directly in the folder (programs copied there by
//            hand look the same as cargo's) and every entry of cargo's own folders whose name holds no hash a `.fingerprint` folder
//            claims. `cargo` = proven cargo's own: a lock file, a dep-info file, or another link to a claimed unit's file. A build
//            folder that keeps anything else may not go whole.
//     sizes  folder sizes to pass to the next call, so an unchanged folder is not walked again
//   profileState(profile) -> a text that changes when anything was built into or removed from the profile
//
// A file with a link outside the item frees nothing, so it counts nothing. Links are never followed inside the profile.
// `.fingerprint` records count nothing either: they are a few KB each and a stat of every file would double the disk reads.

import { lstatSync, readdirSync } from 'node:fs';
import { join } from 'node:path';
import { ARTIFACT_HASH, INCREMENTAL_HASH, parseName } from './generations.mjs';
import { dependencyUse } from './last-use.mjs';

export const KIND = { incremental: 'incremental', test: 'test', unit: 'unit', folder: 'folder' };
const FOLDERS = { deps: 'deps', fingerprint: '.fingerprint', build: 'build', incremental: 'incremental', examples: 'examples' };
const OWN_FOLDERS = new Set(Object.values(FOLDERS));
const CARGO_FILE = /^\.cargo.*lock$|\.d$/;
const PROGRAM_UNIT = /^(test|bench|example)-/;
const NOT_UNIT = /^dep-|\.json$|^invoked\.timestamp$|^output/;

const stat = (path, options) => {
  try {
    return lstatSync(path, options);
  } catch {
    return null;
  }
};
const entries = (dir) => {
  try {
    return readdirSync(dir, { withFileTypes: true });
  } catch {
    return [];
  }
};
const isFolder = (path) => stat(path)?.isDirectory() === true;

// Files with several links, by drive-wide id: exact only as a bigint on Windows.
const linkId = (path) => String(stat(path, { bigint: true })?.ino ?? path);

/** Bytes of `files` and what removing them all frees; `links` = Map id -> size of the files with several links. */
function weigh(files) {
  let own = 0;
  const seen = new Map();
  for (const { path, st } of files) {
    if (st.nlink <= 1) {
      own += st.size;
      continue;
    }
    const id = linkId(path);
    const link = seen.get(id) || { size: st.size, links: st.nlink, here: 0 };
    link.here += 1;
    seen.set(id, link);
  }
  const freed = [...seen.values()].reduce((sum, l) => sum + (l.here >= l.links ? l.size : 0), own);
  return { own, freed, links: [...seen].map(([id, l]) => [id, l.size]) };
}

function filesUnder(dir, out = []) {
  for (const e of entries(dir)) {
    const path = join(dir, e.name);
    if (e.isDirectory()) filesUnder(path, out);
    else {
      const st = stat(path);
      if (st && !st.isSymbolicLink()) out.push({ path, st });
    }
  }
  return out;
}

/** When a folder or a folder directly in it last changed: the last use of an incremental session. */
export const newestOf = (dir) => entries(dir).filter((e) => e.isDirectory())
  .reduce((newest, e) => Math.max(newest, stat(join(dir, e.name))?.mtimeMs ?? 0), stat(dir)?.mtimeMs ?? 0);

function folderSize(dir, newest, ctx) {
  const known = ctx.before[dir];
  const size = known && known.at === newest ? known : { at: newest, ...weigh(filesUnder(dir)) };
  ctx.sizes[dir] = size;
  return size;
}

function fingerprintUnits(profile, ctx) {
  const units = [];
  const root = join(profile, FOLDERS.fingerprint);
  for (const e of entries(root)) {
    const named = e.isDirectory() && parseName(e.name, ARTIFACT_HASH);
    if (!named) continue;
    const dir = join(root, e.name);
    const files = entries(dir).map((f) => f.name);
    const unitFile = files.find((f) => !NOT_UNIT.test(f));
    const stats = (unitFile ? [unitFile] : files).map((f) => stat(join(dir, f))).filter(Boolean);
    const builtMs = Math.max(0, stats.length ? 0 : stat(dir)?.mtimeMs ?? 0, ...stats.map((s) => s.mtimeMs));
    const readMs = ctx.accessTimes ? Math.max(0, ...stats.map((s) => s.atimeMs)) : 0;
    units.push({ hash: named.hash, name: named.crate, dir, unitFile, builtMs, lastUse: Math.max(builtMs, readMs) });
  }
  if (ctx.accessTimes) return units;
  const use = dependencyUse(units.filter((u) => u.unitFile));
  return units.map((u) => ({ ...u, lastUse: use.get(u.hash) ?? u.lastUse }));
}

function artifactFiles(profile, folder, claim) {
  const dir = join(profile, folder);
  if (!isFolder(dir)) return;
  for (const e of entries(dir)) {
    const path = join(dir, e.name);
    const st = stat(path);
    if (st && !st.isSymbolicLink()) claim(parseName(e.name, ARTIFACT_HASH)?.hash, { path, st, dir: st.isDirectory(), name: `${folder}/${e.name}` });
  }
}

function incrementalItems(profile, ctx, { count, kept }) {
  const root = join(profile, FOLDERS.incremental);
  if (!isFolder(root)) return [];
  const items = [];
  for (const e of entries(root)) {
    const path = join(root, e.name);
    if (!e.isDirectory()) {
      kept.push({ name: `${FOLDERS.incremental}/${e.name}`, bytes: stat(path)?.size ?? 0 });
      continue;
    }
    const lastUse = newestOf(path);
    const size = folderSize(path, lastUse, ctx);
    count(size);
    if (parseName(e.name, INCREMENTAL_HASH)) items.push({ kind: KIND.incremental, name: e.name, paths: [path], bytes: size.freed, lastUse });
    else kept.push({ name: `${FOLDERS.incremental}/${e.name}`, bytes: size.own });
  }
  return items;
}

export function inventory(profile, { accessTimes, sizes = {} } = {}) {
  const ctx = { accessTimes, before: sizes, sizes: {} };
  let total = 0;
  const linked = new Map();
  const count = (w) => {
    total += w.own;
    for (const [id, size] of w.links) linked.set(id, size);
  };
  const units = new Map();
  if (isFolder(join(profile, FOLDERS.fingerprint))) for (const u of fingerprintUnits(profile, ctx)) units.set(u.hash, { ...u, files: [], folders: [] });
  const kept = [];
  const claim = (hash, file) => {
    const unit = units.get(hash);
    if (file.dir) {
      const size = folderSize(file.path, newestOf(file.path), ctx);
      count(size);
      if (unit) unit.folders.push({ path: file.path, size });
      else kept.push({ name: file.name, bytes: size.own });
      return;
    }
    count(weigh([file]));
    if (unit) unit.files.push(file);
    else kept.push({ name: file.name, bytes: file.st.size, link: file.st.nlink > 1 && linkId(file.path) });
  };
  for (const folder of [FOLDERS.deps, FOLDERS.examples, FOLDERS.build]) artifactFiles(profile, folder, claim);
  for (const e of entries(profile)) {
    const path = join(profile, e.name);
    const st = stat(path);
    if (!st || (st.isDirectory() && OWN_FOLDERS.has(e.name))) continue;
    if (st.isDirectory()) {
      const size = folderSize(path, newestOf(path), ctx);
      count(size);
      kept.push({ name: e.name, bytes: size.own });
      continue;
    }
    count(weigh([{ path, st }]));
    kept.push({ name: e.name, bytes: st.size, link: st.nlink > 1 && linkId(path), cargo: CARGO_FILE.test(e.name) });
  }
  const items = incrementalItems(profile, ctx, { count, kept });
  const claimed = new Set([...units.values()].flatMap((u) => u.files.filter((f) => f.st.nlink > 1).map((f) => linkId(f.path))));
  for (const u of units.values()) {
    const written = Math.max(0, ...u.files.map((f) => f.st.mtimeMs));
    items.push({
      kind: PROGRAM_UNIT.test(u.unitFile || '') ? KIND.test : KIND.unit,
      name: `${u.name}-${u.hash}`,
      paths: [...u.files.map((f) => f.path), ...u.folders.map((f) => f.path), u.dir],
      bytes: weigh(u.files).freed + u.folders.reduce((sum, f) => sum + f.size.freed, 0),
      lastUse: Math.max(u.lastUse, written),
    });
  }
  for (const size of linked.values()) total += size;
  return { items, total, kept: kept.map(({ name, bytes, link, cargo }) => ({ name, bytes, cargo: Boolean(cargo || (link && claimed.has(link))) })), sizes: ctx.sizes };
}

export const profileState = (profile) => Object.values(FOLDERS).map((f) => Math.round(stat(join(profile, f))?.mtimeMs ?? 0)).join(' ');
