// sweep.mjs — keep the build output of every drive under its cap and its free space over its floor (KIT-D214, KIT-T2267).
//
//   sweep({ roots, trigger?, dryRun?, idle?, walk?, drive?, deadlineMs?, now?, cfg?, holds?, excluded?, system? }) -> receipt
//     idle    also clear what nobody used for cfg.idleDays, whatever the drive holds (the nightly run)
//     walk    look for build folders under the roots first; a machine with no ledger always does
//     drive   only the drive with this id
//     system  { processes, budgetHolds, lock, lockedNow } replaces the operating-system reads (tests)
//   Nothing is deleted unless cfg.mode is 'enforce' and dryRun is off; the receipt then lists what would go (`dryRun: true`).
//   `busy: true` = another sweep is running and this one did nothing.
//
// What counts against a cap is every profile folder on the drive, held, unverified and hand-kept content included. What may go is
// inventory.mjs's items of a verified folder that is not held and not in use, and a build folder that may be deleted whole
// (safety.mjs) and that nobody used for cfg.idleDays. The order is prune.mjs's: least recently used first.

import { passDrive } from './drive-pass.mjs';
import { budgetHolds, processSnapshot } from './guard.mjs';
import { readHolds } from './holds.mjs';
import { claimSweep, knownFolders } from './ledger.mjs';
import { heldByCargo, holdProfile } from './profile-lock.mjs';
import { ENFORCE, readStorageConfig } from './storage-config.mjs';
import { folders, walkFolders } from './survey.mjs';

const MS_PER_DAY = 24 * 60 * 60 * 1000;
const SYSTEM = { processes: processSnapshot, budgetHolds, lock: holdProfile, lockedNow: heldByCargo };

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
  const os = { ...SYSTEM, ...system };
  const enforcing = cfg.mode === ENFORCE && !dryRun;
  const receipt = {
    at: new Date(now).toISOString(), root: roots.join(', '), trigger, mode: cfg.mode, dryRun: !enforcing, buildDirs: 0, profiles: 0,
    removed: 0, wholeDirs: 0, bytes: 0, failed: 0, unverifiedDirs: [], held: [], kept: [], skipped: [], drives: [],
  };
  const release = claimSweep();
  if (!release) return { ...receipt, busy: true };
  try {
    if (walk || !knownFolders().length) walkFolders(roots, { excluded });
    const all = folders({ roots, holds, excluded });
    receipt.buildDirs = all.length;
    receipt.profiles = all.reduce((n, f) => n + f.profiles.length, 0);
    const live = ({ holdsOnly = false } = {}) => ({ processes: holdsOnly ? null : os.processes(), holds: os.budgetHolds() });
    let seen = null;
    const state = () => (seen ??= live());
    const ctx = { state, os, live, cfg, now, idle, idleSince: now - cfg.idleDays * MS_PER_DAY, deadline: Date.now() + deadlineMs, enforcing, trigger };
    for (const [id, profiles] of Map.groupBy(all.flatMap((f) => f.profiles), (p) => p.drive.id)) {
      if (!drive || drive === id) addTo(receipt, await passDrive(profiles, ctx));
    }
    return receipt;
  } finally {
    release();
  }
}
