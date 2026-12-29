// discover.mjs — find cargo build dirs at ANY depth under a root (KIT-T636).
//
//   findBuildDirs(root, skip?) -> [BuildDir]   `skip(dir)` true leaves a folder and all beneath it unread
//   BuildDir = { dir, primary, cargo, profiles: [profileDir], lanes: [BuildDir] }
//
// The walk is unbounded: it prunes node_modules/.git/.venv and never descends into a build dir it
// found. A dir is a build dir when it holds a profile dir (debug,
// release, <triple>/<profile>); a child of a build dir that is itself a build dir is a broker
// lane. A profile dir holds .fingerprint, deps or incremental.
//
// `cargo` is the verified flag: a profile dir holds a .fingerprint AND either the CACHEDIR.TAG's first
// line is cargo's exact signature or the dir is a primary target beside a Cargo.toml (a build dir
// cargo made before it wrote tags carries none). Only a verified build dir may be pruned or deleted,
// because a marker file can be planted in source; the unverified ones are still listed for read-only nags.
// `primary` is <crate-root>/target outside a worktree: pruned, never deleted whole.
//
// The one link followed is a primary target's debug or release folder (moved to another drive), and only
// to a folder with profile markers outside any source tree (KIT-T2223). The profile keeps the link's path.

import { existsSync, lstatSync, readdirSync, readFileSync, realpathSync } from 'node:fs';
import { basename, dirname, join, sep } from 'node:path';
import { outsideSource } from './safety.mjs';

export const CACHE_TAG_SIGNATURE = 'Signature: 8a477f597d28d172789f06886806bc55';
const PRUNED = new Set(['node_modules', '.git', '.venv']);
const PROFILE_NAMES = new Set(['debug', 'release']);
const PROFILE_MARKERS = ['.fingerprint', 'deps', 'incremental'];
const CACHE_TAG = 'CACHEDIR.TAG';
const TRIPLE_ARCH = /^(x86_64|aarch64|i[3-6]86|arm\w*|thumb\w+|wasm(32|64)|riscv\w+|powerpc\w*|s390x|mips\w*|loongarch\w+)-/;
const MAX_LANE_DEPTH = 3;

const readEntries = (dir) => {
  try {
    return readdirSync(dir, { withFileTypes: true });
  } catch {
    return [];
  }
};
const subdirs = (dir) => readEntries(dir).filter((e) => e.isDirectory() && !e.isSymbolicLink());

export const isProfileDir = (dir) => PROFILE_MARKERS.some((m) => existsSync(join(dir, m)));
const hasFingerprint = (dir) => existsSync(join(dir, '.fingerprint'));
const isTriple = (name) => TRIPLE_ARCH.test(name);

function hasCargoSignature(dir) {
  try {
    return readFileSync(join(dir, CACHE_TAG), 'utf8').split(/\r?\n/, 1)[0].trim() === CACHE_TAG_SIGNATURE;
  } catch {
    return false;
  }
}

const isPrimary = (dir) =>
  basename(dir) === 'target' && existsSync(join(dirname(dir), 'Cargo.toml')) && !dir.split(sep).includes('worktrees');

/** The real folder behind a followable profile link, or null: not a link, not followable, dangling or looping. */
export function linkedProfile(path) {
  if (!PROFILE_NAMES.has(basename(path)) || !isPrimary(dirname(path))) return null;
  try {
    if (!lstatSync(path).isSymbolicLink()) return null;
    const real = realpathSync(path);
    return isProfileDir(real) && outsideSource(real) ? real : null;
  } catch {
    return null;
  }
}

/** Profile dirs directly under a build dir: debug/release and <triple>/<profile>. */
export function profileDirsOf(buildDir) {
  const found = [];
  for (const e of readEntries(buildDir)) {
    const path = join(buildDir, e.name);
    if (PROFILE_NAMES.has(e.name)) {
      if (e.isSymbolicLink() ? linkedProfile(path) : e.isDirectory() && isProfileDir(path)) found.push(path);
    } else if (e.isDirectory() && isTriple(e.name)) {
      for (const p of subdirs(path)) if (isProfileDir(join(path, p.name))) found.push(join(path, p.name));
    }
  }
  return found;
}

function describe(dir, primary, depth) {
  const profiles = profileDirsOf(dir);
  if (!profiles.length) return null;
  const lanes = [];
  if (depth < MAX_LANE_DEPTH) {
    for (const e of subdirs(dir)) {
      if (PROFILE_NAMES.has(e.name) || isTriple(e.name)) continue;
      const lane = describe(join(dir, e.name), false, depth + 1);
      if (lane) lanes.push(lane);
    }
  }
  const cargo = (primary || hasCargoSignature(dir)) && profiles.some(hasFingerprint);
  return { dir, primary, cargo, profiles, lanes };
}

/** The folders directly in `dir` that a walk goes into. */
export const walkable = (dir) => subdirs(dir).filter((e) => !PRUNED.has(e.name)).map((e) => join(dir, e.name));

export function findBuildDirs(root, skip = () => false) {
  const found = [];
  const walk = (dir) => {
    if (skip(dir)) return;
    const here = describe(dir, isPrimary(dir), 0);
    if (here) {
      found.push(here);
      return;
    }
    for (const inner of walkable(dir)) walk(inner);
  };
  walk(root);
  return found;
}

/** Every profile dir of a build dir and its lanes. */
export const allProfiles = (b) => [...b.profiles, ...b.lanes.flatMap(allProfiles)];

/** The verified profile dirs a sweep may prune: those holding a .fingerprint. */
export const sweepableProfiles = (b) => (b.cargo ? b.profiles.filter(hasFingerprint) : []);

/** The BuildDir rooted at `dir`, or null when it is not one. */
export const buildDirAt = (dir) => describe(dir, isPrimary(dir), 0);
