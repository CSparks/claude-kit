// roots.mjs — where this machine's build folders are looked for (KIT-T2267).
//
//   devRoot()        -> the parent folder most registered projects share, or null
//   scanRoots()      -> [folder]   devRoot() and every registered project outside it
//   excludedRoots()  -> [folder]   trees the kit stays out of (re-exported): not walked, not measured, not cleared

import { dirname, resolve } from 'node:path';
import { readRegistry } from '../../hooks/lib/registry.mjs';
import { within } from './guard.mjs';

export { excludedRoots } from '../../hooks/lib/excluded-trees.mjs';

export function devRoot(projects = Object.values(readRegistry().projects)) {
  const counts = new Map();
  for (const path of projects) {
    const parent = dirname(resolve(path));
    counts.set(parent, (counts.get(parent) || 0) + 1);
  }
  return [...counts].sort((a, b) => b[1] - a[1])[0]?.[0] ?? null;
}

export function scanRoots(projects = Object.values(readRegistry().projects)) {
  const root = devRoot(projects);
  return root ? [root, ...new Set(projects.map((p) => resolve(p)).filter((p) => !within(p, root)))] : [];
}
