// status.mjs — the build storage of this machine, read from the ledger without walking anything (KIT-T2267).
//
//   driveStatus({ measures?, cfg? }) -> [{ id, total, free, cap, floor, output, projects, near, over, under, lastClearing }]
//     near   output is within NEAR_SHARE of the cap, or free space is under the level a clearing would restore
//   outputLine(status)    -> "road-generator 48.0 GB, marblequest 23.6 GB", largest first
//   statusLines()         -> the whole readout (`build-sweep.mjs --status`)
//   sessionLines()        -> the session-start lines: none while every drive has room and the limits are enforced

import { driveOf } from './drives.mjs';
import { allMeasures, readDrive } from './ledger.mjs';
import { gb, lastReceipt } from './receipt.mjs';
import { isScheduled } from './schedule.mjs';
import { ENFORCE, limitsFor, readStorageConfig, storageConfigPath } from './storage-config.mjs';

const NEAR_SHARE = 0.9;
const STALE_DAYS = 3;
const MS_PER_DAY = 24 * 60 * 60 * 1000;
const COMMAND = 'node <kit>/scripts/build-sweep.mjs';

export function driveStatus({ measures = allMeasures(), cfg = readStorageConfig() } = {}) {
  const drives = new Map();
  for (const m of measures) {
    const drive = driveOf(m.profile);
    if (!drive) continue;
    const at = drives.get(drive.id) || { ...drive, ...limitsFor(drive, cfg), output: 0, projects: {} };
    at.output += m.total;
    at.projects[m.project] = (at.projects[m.project] || 0) + m.total;
    drives.set(drive.id, at);
  }
  return [...drives.values()].map((d) => ({
    ...d, over: d.output > d.cap, under: d.free < d.floor, near: d.output > d.cap * NEAR_SHARE || d.free < d.freeTarget, lastClearing: readDrive(d.id).lastClearing || null,
  })).sort((a, b) => a.id.localeCompare(b.id));
}

export const outputLine = (status) => Object.entries(status.projects).sort((a, b) => b[1] - a[1]).map(([name, bytes]) => `${name} ${gb(bytes)} GB`).join(', ') || 'none measured';

function clearingLine(last) {
  if (!last) return 'never cleared under these limits';
  return `last cleared ${last.at.slice(0, 16).replace('T', ' ')} UTC (${last.trigger}): ${last.removed} item(s), ${gb(last.bytes)} GB${last.short ? `, still ${gb(last.short)} GB short` : ''}`;
}

const roomLine = (d) => `${d.id} ${gb(d.free)} GB free of ${gb(d.total)}, floor ${gb(d.floor)}; build output ${gb(d.output)} GB, cap ${gb(d.cap)}`;

export function statusLines() {
  const cfg = readStorageConfig();
  const last = lastReceipt();
  const drives = driveStatus({ cfg });
  return [
    `build storage: limits are ${cfg.mode === ENFORCE ? 'enforced' : 'only reported, nothing is deleted'} (${storageConfigPath()}); the scheduled job is ${isScheduled() ? 'installed' : 'NOT installed'}; last run ${last ? last.at.slice(0, 16).replace('T', ' ') + ' UTC' : 'never'}`,
    ...drives.flatMap((d) => [`${roomLine(d)}${d.under ? '  UNDER ITS FLOOR' : ''}${d.over ? '  OVER ITS CAP' : ''}`, `  ${outputLine(d)}`, `  ${clearingLine(d.lastClearing)}`]),
    ...(drives.length ? [] : [`nothing measured yet: ${COMMAND} --dry-run`]),
  ];
}

export function sessionLines() {
  const lines = [];
  const cfg = readStorageConfig();
  const last = lastReceipt();
  const days = last ? Math.floor((Date.now() - Date.parse(last.at)) / MS_PER_DAY) : Infinity;
  if (!isScheduled()) lines.push(`BUILD STORAGE NOT KEPT IN BOUNDS: the scheduled job is not installed. Install: ${COMMAND} --install`);
  else if (days >= STALE_DAYS) lines.push(`BUILD STORAGE NOT KEPT IN BOUNDS: the scheduled job ${last ? `last ran ${days}d ago` : 'has never run'}. Check the task, or run: ${COMMAND}`);
  if (cfg.mode !== ENFORCE) lines.push(`BUILD STORAGE LIMITS ARE ONLY REPORTED: nothing is deleted until "mode" is "${ENFORCE}" in ${storageConfigPath()}`);
  for (const d of driveStatus({ cfg }).filter((s) => s.near)) lines.push(`BUILD STORAGE NEAR ITS LIMIT: ${roomLine(d)} (${outputLine(d)})`);
  return lines;
}
