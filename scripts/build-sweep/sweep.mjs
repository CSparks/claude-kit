// sweep.mjs — one pass over every cargo build dir under a root (KIT-T636).
//
//   sweep(root, { dryRun, now, snapshot }) -> receipt
//
// Only verified cargo build dirs (discover.mjs) are touched. Per profile dir: drop the older
// generations in deps/, .fingerprint/, build/, incremental/ (the newest generation of each crate
// always survives). A build dir that may be deleted whole (safety.mjs) and has had nothing
// modified anywhere inside it for IDLE_DAYS goes whole. A repo with cargo running against it, a
// live broker lock or a live build-budget hold inside it is skipped, judged right before that repo is swept. A build dir on the hold list (holds.mjs) is never touched and is reported as held with
// its size. Unverified build dirs are never touched; the receipt lists each with its size.

import { existsSync } from 'node:fs';
import { join, relative, sep } from 'node:path';
import { allProfiles, findBuildDirs, sweepableProfiles } from './discover.mjs';
import { processSnapshot, skipReason } from './guard.mjs';
import { heldBy, readHolds } from './holds.mjs';
import { planProfile, removeAll, touchedSince, treeSize } from './prune.mjs';
import { wholeDirBlocker } from './safety.mjs';
import { liveHolds } from '../broker/build-slot-store.mjs';

// The live build slots; a slot store that cannot be read defers nothing it cannot see, the process list still guards.
const liveSlots = (read) => { try { return read(); } catch { return []; } };

export const IDLE_DAYS = 14;
const MS_PER_DAY = 24 * 60 * 60 * 1000;

export function repoOf(dir, root) {
  const segments = relative(root, dir).split(sep);
  return segments.length > 1 && !existsSync(join(root, '.git')) ? join(root, segments[0]) : root;
}

const flatten = (b) => [b, ...b.lanes.flatMap(flatten)];

function sweepBuild(b, ctx, tally, parent = null) {
  for (const lane of b.lanes) sweepBuild(lane, ctx, tally, b);
  const hold = heldBy(b.dir, ctx.holds);
  if (hold) {
    ctx.receipt.held.push({ dir: relative(ctx.root, b.dir).split(sep).join('/') || b.dir, bytes: treeSize(b.dir), reason: hold.reason, date: hold.date });
    return;
  }
  if (!b.cargo) {
    ctx.receipt.unverified += 1;
    ctx.receipt.unverifiedDirs.push({ dir: relative(ctx.root, b.dir).split(sep).join('/') || b.dir, bytes: treeSize(b.dir) });
    return;
  }
  const deletable = !wholeDirBlocker(b, ctx.root, parent) && !touchedSince(b.dir, ctx.now - IDLE_DAYS * MS_PER_DAY);
  if (deletable) {
    tally(removeAll([{ path: b.dir, bytes: treeSize(b.dir) }], ctx.dryRun), true);
    return;
  }
  for (const profile of sweepableProfiles(b)) tally(removeAll(planProfile(profile), ctx.dryRun), false);
}

// `snapshot` is the cargo/rustc process list, or a function that takes it; `buildHolds` lists the live build-budget slots. Both are
// read again right before each repo is swept: a sweep takes minutes, and a build that starts meanwhile defers its repo (KIT-T1689).
export function sweep(root, { dryRun = false, now = Date.now(), snapshot = processSnapshot, holds = readHolds(), buildHolds = liveHolds } = {}) {
  const current = () => (typeof snapshot === 'function' ? snapshot() : snapshot);
  const builds = findBuildDirs(root);
  const byRepo = new Map();
  for (const b of builds) {
    const repo = repoOf(b.dir, root);
    byRepo.set(repo, [...(byRepo.get(repo) || []), b]);
  }
  const receipt = {
    at: new Date(now).toISOString(), root, dryRun, buildDirs: builds.flatMap(flatten).length,
    profiles: builds.reduce((n, b) => n + allProfiles(b).length, 0),
    removed: 0, wholeDirs: 0, bytes: 0, failed: 0, unverified: 0, unverifiedDirs: [], held: [], repos: {}, skipped: [],
  };
  for (const [repo, list] of byRepo) {
    const reason = skipReason(repo, list, current(), root, liveSlots(buildHolds));
    const name = relative(root, repo) || repo;
    if (reason) {
      receipt.skipped.push({ repo: name, reason });
      continue;
    }
    const stats = (receipt.repos[name] = { removed: 0, bytes: 0 });
    const tally = (r, whole) => {
      for (const t of [receipt, stats]) {
        t.removed += r.count;
        t.bytes += r.bytes;
      }
      receipt.failed += r.failed;
      if (whole) receipt.wholeDirs += r.count;
    };
    for (const b of list) sweepBuild(b, { now, dryRun, root, receipt, holds }, tally);
  }
  return receipt;
}
