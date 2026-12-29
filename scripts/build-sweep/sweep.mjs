// sweep.mjs — keep the build output of every drive under its cap and its free space over its floor (KIT-D214, KIT-T2267).
//
//   sweep({ roots, trigger?, dryRun?, idle?, walk?, drive?, deadlineMs?, now?, cfg?, holds?, excluded?, system? }) -> receipt
//     idle    also delete whole non-primary build folders nobody used for cfg.idleDays, whatever the drive holds (the nightly run,
//             KIT-D106); nothing else ever goes for being idle
//     walk    look for build folders under the roots first; a machine with no ledger always does
//     deadlineMs   after this long nothing more is read or deleted; the ledger keeps what was read, so the next run carries on
//     drive   only the drive with this id
//     system  { processes, budgetHolds, lock, lockedNow, driveOf, lockHoldMs } replaces the operating-system reads (tests)
//   Nothing is deleted unless cfg.mode is 'enforce' and dryRun is off; the receipt then lists what would go (`dryRun: true`).
//   `busy: true` = another sweep is running and this one did nothing. `walked` = it looked for build folders, true when everywhere;
//   `lookedFor` = { never, oldest } (survey.mjs's walkState).
//
// What counts against a cap is every profile folder on the drive, held, unverified and hand-kept content included. Past a limit,
// inventory.mjs's items of a verified folder that is not held go in prune.mjs's order; a folder in use gives only compile cache,
// between two builds (clear.mjs).

import { passDrive } from './drive-pass.mjs';
import { driveOf } from './drives.mjs';
import { budgetHolds, processSnapshot } from './guard.mjs';
import { readHolds } from './holds.mjs';
import { claimSweep, knownFolders } from './ledger.mjs';
import { heldByCargo, holdProfile } from './profile-lock.mjs';
import { ENFORCE, readStorageConfig } from './storage-config.mjs';
import { folders, walkFolders, walkState } from './survey.mjs';

const MS_PER_DAY = 24 * 60 * 60 * 1000;
const SYSTEM = { processes: processSnapshot, budgetHolds, lock: holdProfile, lockedNow: heldByCargo, driveOf };

function addTo(receipt, { report, left, tally }) {
  receipt.drives.push(report);
  for (const [key, n] of Object.entries(tally)) receipt[key] += n;
  const of = (why) => left.filter((l) => l.why === why);
  receipt.held.push(...of('held'));
  receipt.unverifiedDirs.push(...of('unverified'));
  receipt.kept.push(...of('kept'));
  receipt.skipped.push(...of('busy').map((l) => ({ ...l, repo: l.dir })));
}

export async function sweep({
  roots, trigger = 'manual', dryRun = false, idle = true, walk = false, drive = null, deadlineMs = Infinity, now = Date.now(),
  cfg = readStorageConfig(), holds = readHolds(), excluded = [], system = {},
}) {
  const begun = Date.now();
  const os = { ...SYSTEM, ...system };
  const enforcing = cfg.mode === ENFORCE && !dryRun;
  const receipt = {
    at: new Date(now).toISOString(), root: roots.join(', '), trigger, mode: cfg.mode, dryRun: !enforcing, buildDirs: 0, profiles: 0,
    removed: 0, wholeDirs: 0, bytes: 0, failed: 0, unverifiedDirs: [], held: [], kept: [], skipped: [], drives: [],
  };
  const release = claimSweep();
  if (!release) return { ...receipt, busy: true };
  try {
    // A walk gets at most half of the time, so that the drives are judged every night.
    if (walk || !knownFolders().length) receipt.walked = walkFolders(roots, { excluded, deadline: begun + deadlineMs / 2 });
    const { never, oldest } = walkState(roots, { excluded });
    receipt.lookedFor = { never, oldest };
    const all = folders({ roots, holds, excluded });
    receipt.buildDirs = all.length;
    receipt.profiles = all.reduce((n, f) => n + f.profiles.length, 0);
    const live = ({ holdsOnly = false } = {}) => ({ processes: holdsOnly ? null : os.processes(), holds: os.budgetHolds() });
    let seen = null;
    const state = () => (seen ??= live());
    const ctx = { state, os, live, cfg, now, idle, idleSince: now - cfg.idleDays * MS_PER_DAY, deadline: begun + deadlineMs, enforcing, trigger };
    for (const [id, profiles] of Map.groupBy(all.flatMap((f) => f.profiles), (p) => p.drive.id)) {
      if (!drive || drive === id) addTo(receipt, await passDrive(profiles, ctx));
    }
    return receipt;
  } finally {
    release();
  }
}
