// safety.mjs — may a build dir be deleted whole? (KIT-T636)
//
//   wholeDirBlocker(buildDir, root, parent) -> a reason string, or null when deletion is allowed
//   foreignEntry(buildDir) -> the first entry beside the profile folders that cargo did not make (screenshots, notes, an old copy), or
//                             null; what lies inside a profile folder is inventory.mjs's `kept`
//
// The sweep runs unattended with recursive rm, and every marker it recognises can be planted in
// source. So a whole-dir delete needs all of: a verified cargo build dir, not the scan root, not a
// primary target, a target-shaped name (or a lane of a target), none of Cargo.toml / .git / src
// inside, and not one path tracked by git. If git cannot answer, the dir is kept.

import { execFileSync } from 'node:child_process';
import { existsSync, readdirSync } from 'node:fs';
import { basename, dirname, join, resolve, sep } from 'node:path';

const CARGO_ENTRIES = new Set(['CACHEDIR.TAG', '.rustc_info.json', '.rustdoc_fingerprint.json', '.future-incompat-report.json', 'doc']);
const TARGET_NAME = /^(target|target-.+|.+-target)$/;
const SOURCE_MARKERS = ['Cargo.toml', '.git', 'src'];

const CHECKOUT_MARKERS = ['.git', 'Cargo.toml'];

/** May a folder reached through a link be pruned? Not when it holds source, or lies inside a git checkout or a crate. */
export function outsideSource(real) {
  if (SOURCE_MARKERS.some((m) => existsSync(join(real, m)))) return false;
  for (let dir = real; dirname(dir) !== dir;) {
    dir = dirname(dir);
    if (CHECKOUT_MARKERS.some((m) => existsSync(join(dir, m)))) return false;
  }
  return true;
}

function trackedReason(dir) {
  try {
    const out = execFileSync('git', ['ls-files', '--', '.'], { cwd: dir, encoding: 'utf8', maxBuffer: 1 << 26, stdio: ['ignore', 'pipe', 'ignore'], windowsHide: true });
    return out.trim() ? 'git tracks files inside it' : null;
  } catch {
    return 'git could not confirm it is untracked';
  }
}

export function foreignEntry(b) {
  const mine = [...b.profiles, ...b.lanes.map((l) => l.dir)];
  const search = (dir) => {
    for (const name of readdirSync(dir)) {
      const path = join(dir, name);
      if (mine.includes(path) || CARGO_ENTRIES.has(name)) continue;
      const inside = mine.some((p) => p.startsWith(path + sep)) ? search(path) : path;
      if (inside) return inside;
    }
    return null;
  };
  return search(b.dir) || b.lanes.map(foreignEntry).find(Boolean) || null;
}

export function wholeDirBlocker(b, root, parent) {
  if (!b.cargo) return 'not a verified cargo build dir';
  if (resolve(b.dir) === resolve(root)) return 'it is the scan root';
  if (b.primary) return 'it is the primary target';
  const targetShaped = TARGET_NAME.test(basename(b.dir)) || TARGET_NAME.test(basename(dirname(b.dir))) || Boolean(parent?.cargo);
  if (!targetShaped) return 'its name is not a target dir';
  const marker = SOURCE_MARKERS.find((m) => existsSync(join(b.dir, m)));
  if (marker) return `it contains ${marker}`;
  const foreign = foreignEntry(b);
  if (foreign) return `cargo did not make ${foreign}`;
  return trackedReason(b.dir);
}
