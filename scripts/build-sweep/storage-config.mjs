// storage-config.mjs — the build storage limits of this machine (KIT-D214, KIT-T2267).
//
//   storageConfigPath()       -> <sweepHome>/claude-kit-build-storage.json, the one place a machine overrides a limit
//   readStorageConfig(file?)  -> { mode, idleDays, capGb, floorGb, drives }
//     mode      'enforce' clears and refuses; anything else, a missing or an unreadable file included, only reports
//     capGb / floorGb          this machine's cap and floor for every drive
//     drives    { "E:": { capGb, floorGb } }   the same per drive, keyed by driveOf().id; wins over the machine value
//   limitsFor(drive, cfg)     -> { cap, floor, capTarget, freeTarget, stopAt } in bytes
//     cap       250 GB, or half the drive when that is smaller
//     floor     40 GB, or a tenth of the drive when that is larger, never over 100 GB and never over a quarter of the drive
//     capTarget / freeTarget   where a clearing stops, past the limit that started it, so it does not start on every build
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
const FREE_TARGET_SHARE = 1.25;
const STOP_SHARE = 0.25;
const IDLE_DAYS = 14;

export const storageConfigPath = () => join(sweepHome(), FILE);

const positive = (v) => (Number.isFinite(v) && v > 0 ? v : undefined);
const gbPair = (raw) => ({ capGb: positive(raw?.capGb), floorGb: positive(raw?.floorGb) });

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
  return { cap, floor, capTarget: cap * CAP_TARGET_SHARE, freeTarget: floor * FREE_TARGET_SHARE, stopAt: floor * STOP_SHARE };
}
