// untracked.mjs — the backed-up files git did not track, copied into the checkout by land-patch (KIT-T2069).
//
//   planUntracked({ dir, root, realRoot, manifest, matches, now }) -> { copy, same, conflicts, problems }
//     dir      the folder holding the files at their checkout paths; it lies inside the manifest's folder; each file must show
//              the age a manifest does (manifest.mjs ageProblem) before its bytes are read as vouched for
//     copy     [{ rel, bytes, to, hash }] files to write: no file at the path yet; the bytes are the ones the manifest was checked on
//     same     [rel] files the checkout already holds with the same bytes
//     conflicts [{ rel, why }] a file the checkout holds with other bytes (never overwritten)
//     problems [string] anything that refuses the whole run: no manifest entry, a hash that differs, a link, a protected or
//              outside path
//   copyUntracked(copy) -> [rel]    creates each file (never over an existing one) and checks the bytes it wrote

import { existsSync, lstatSync, mkdirSync, readFileSync, readdirSync, statSync, writeFileSync } from 'node:fs';
import { dirname, join, relative, sep } from 'node:path';
import { hashOf } from '../../hooks/lib/tool-writes.mjs';
import { inside, linkOnTheWay, protectedProblem, realTarget } from '../move-lines/guard.mjs';
import { ageProblem, verifyBytes } from './manifest.mjs';

const slashed = (p) => p.split(sep).join('/');

function filesBelow(dir) {
  return readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    const path = join(dir, entry.name);
    if (entry.isSymbolicLink()) return [{ path, link: true }];
    return entry.isDirectory() ? filesBelow(path) : [{ path }];
  });
}

/** '' when `rel` may be written at `to` in the checkout, else why not: outside it, behind a symlink, or a protected path. */
export function destinationProblem(rel, to, realRoot) {
  const real = realTarget(to);
  if (real === null || !inside(realRoot, real)) return `${rel} would land outside the checkout`;
  const link = linkOnTheWay(to, realRoot);
  if (link) return `${link} is a symlink on the way to ${rel}`;
  const protectedReason = protectedProblem(rel, realRoot, real);
  return protectedReason ? `${rel} is ${protectedReason}` : '';
}

export function planUntracked({ dir, root, realRoot, manifest, matches, now = Date.now() }) {
  const plan = { copy: [], same: [], conflicts: [], problems: [] };
  let found;
  try { found = filesBelow(dir); } catch (e) { return { ...plan, problems: [`${dir} cannot be read: ${e.message}`] }; }
  for (const { path, link } of found) {
    const rel = slashed(relative(dir, path));
    if (!matches(rel)) continue;
    if (link) { plan.problems.push(`${rel} in ${dir} is a symlink`); continue; }
    const bytes = readFileSync(path);
    const bad = ageProblem(path, statSync(path), now) || verifyBytes(manifest, path, bytes) || destinationProblem(rel, join(root, rel), realRoot);
    if (bad) { plan.problems.push(bad); continue; }
    const to = join(root, rel);
    if (!existsSync(to)) plan.copy.push({ rel, bytes, to, hash: hashOf(bytes) });
    else if (lstatSync(to).isFile() && readFileSync(to).equals(bytes)) plan.same.push(rel);
    else plan.conflicts.push({ rel, why: 'the checkout already holds a different file there; it is not overwritten' });
  }
  return plan;
}

export function copyUntracked(copy) {
  return copy.flatMap(({ rel, bytes, to, hash }) => {
    mkdirSync(dirname(to), { recursive: true });
    writeFileSync(to, bytes, { flag: 'wx' });
    if (hashOf(readFileSync(to)) !== hash) throw new Error(`${rel} changed while it was copied`);
    return [rel];
  });
}
