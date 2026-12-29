// storage-config.mjs — the build storage limits of this machine (KIT-D214, KIT-T2267).
//
//   storageConfigPath()       -> <sweepHome>/claude-kit-build-storage.json, the one place a machine overrides a limit
//   readStorageConfig(file?)  -> { mode, idleDays, capGb, floorGb, drives }
//     mode      'enforce' clears and refuses; anything else, a missing or an unreadable file included, only reports
//     idleDays  a whole non-primary build folder unused this long goes even inside the limits (KIT-D106); 14 when not given. More days
//               than have passed since 1970 (36500) turn that off
//     capGb / floorGb          this machine's cap and floor for every drive
//     startGb / targetGb       the free space a clearing starts under and the free space it stops at
//     drives    { "E:": { capGb, floorGb, startGb, targetGb } }   the same per drive, keyed by driveOf().id; wins over the machine value
//   limitsFor(drive, cfg)     -> { cap, floor, capTarget, startFree, freeTarget, stopAt } in bytes
//     cap       250 GB, or half the drive when that is smaller
//     floor     40 GB, or a tenth of the drive when that is larger, never over 100 GB and never over a quarter of the drive
//     startFree    one and a half floors: a clearing starts here, while builds still have room
//     freeTarget   two floors: where it stops, the margin builds use before the next one
//     capTarget    where a clearing for the cap stops
//     stopAt    a running build is stopped when free space falls below this

import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { sweepHome } from './receipt.mjs';

export const GIB = 1024 ** 3;
export const ENFORCE = 'enforce';
export const REPORT = 'report';

const FILE = 'claude-kit-build-storage.json';
const CAP_GB = 250;
const CAP_DRIVE_SHARE = 0.5;
const FLOOR_MIN_GB = 40;
const FLOOR_MAX_GB = 100;
const FLOOR_DRIVE_SHARE = 0.1;
const FLOOR_LARGEST_SHARE = 0.25;
const CAP_TARGET_SHARE = 0.85;
const FREE_START_SHARE = 1.5;
const FREE_TARGET_SHARE = 2;
const STOP_SHARE = 0.25;
const IDLE_DAYS = 14;

export const storageConfigPath = () => join(sweepHome(), FILE);

const positive = (v) => (Number.isFinite(v) && v > 0 ? v : undefined);
const KEYS = ['capGb', 'floorGb', 'startGb', 'targetGb'];
const gbPair = (raw) => Object.fromEntries(KEYS.map((key) => [key, positive(raw?.[key])]));

export function readStorageConfig(file = storageConfigPath()) {
  let raw = {};
  try {
    raw = JSON.parse(readFileSync(file, 'utf8')) || {};
  } catch {
    /* defaults, report only */
  }
  const drives = Object.entries(raw.drives || {}).map(([id, d]) => [id.toUpperCase(), gbPair(d)]);
  return {
    mode: raw.mode === ENFORCE ? ENFORCE : REPORT,
    idleDays: positive(raw.idleDays) ?? IDLE_DAYS,
    ...gbPair(raw),
    drives: Object.fromEntries(drives),
  };
}

export function limitsFor(drive, cfg = readStorageConfig()) {
  const own = cfg.drives[drive.id.toUpperCase()] || {};
  const capGb = own.capGb ?? cfg.capGb;
  const floorGb = own.floorGb ?? cfg.floorGb;
  const share = Math.min(Math.max(FLOOR_MIN_GB * GIB, drive.total * FLOOR_DRIVE_SHARE), FLOOR_MAX_GB * GIB, drive.total * FLOOR_LARGEST_SHARE);
  const cap = capGb ? capGb * GIB : Math.min(CAP_GB * GIB, drive.total * CAP_DRIVE_SHARE);
  const floor = floorGb ? floorGb * GIB : share;
  const [startGb, targetGb] = [own.startGb ?? cfg.startGb, own.targetGb ?? cfg.targetGb];
  const startFree = Math.max(floor, startGb ? startGb * GIB : floor * FREE_START_SHARE);
  const freeTarget = Math.max(startFree, targetGb ? targetGb * GIB : floor * FREE_TARGET_SHARE);
  return { cap, floor, capTarget: cap * CAP_TARGET_SHARE, startFree, freeTarget, stopAt: floor * STOP_SHARE };
}
