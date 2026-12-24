// drive-pass.mjs — one drive's build output judged against its limits, then previewed or cleared (KIT-T2267).
//
//   limitState(drive, output, cfg) -> { ...limitsFor, over, under, need }   `need` = bytes to clear to be back at the targets
//   passDrive(profiles, ctx) -> { report, left, tally }
//     ctx = { state(), os, live, cfg, now, idle, idleSince, deadline, enforcing, trigger }   state() = guard.mjs's reads, taken once
//     report  { id, total, free, cap, floor, need, output, projects, clearable, cleared, rows, items?, waiting? }
//             `items` (a preview only) names every path; `waiting` = nothing could be cleared a moment ago, so nothing was tried
//     left    [{ why: 'held'|'unverified'|'busy'|'kept', dir, drive, bytes, reason?, date?, count? }]   what stays, and why
//     tally   { removed, wholeDirs, bytes, failed }

import { readdirSync } from 'node:fs';
import { join, sep } from 'node:path';
import { clearItems, itemKey } from './clear.mjs';
import { driveOf } from './drives.mjs';
import { inUse } from './guard.mjs';
import { KIND } from './inventory.mjs';
import { patchDrive, readDrive } from './ledger.mjs';
import { chooseItems, touchedSince, treeSize } from './prune.mjs';
import { limitsFor } from './storage-config.mjs';
import { measure } from './survey.mjs';

const MS_PER_MINUTE = 60 * 1000;
const MS_PER_DAY = 24 * 60 * MS_PER_MINUTE;
const RETRY_EXHAUSTED_MS = 15 * MS_PER_MINUTE;
const MAX_ROUNDS = 5;
const REASON = { idle: 'idle', limit: 'limit' };

export const slashed = (p) => p.split(sep).join('/');
const sum = (list, pick) => list.reduce((n, x) => n + pick(x), 0);

export function limitState(drive, output, cfg) {
  const limits = limitsFor(drive, cfg);
  const over = output > limits.cap;
  const under = drive.free < limits.floor;
  const need = Math.max(over ? output - limits.capTarget : 0, under ? limits.freeTarget - drive.free : 0);
  return { ...limits, over, under, need };
}

// One item for a folder nobody used for weeks, with its lanes; null when it must stay or was used since.
function wholeFolder(folder, all, idleSince) {
  const inside = all.filter((f) => f === folder || f.dir.startsWith(folder.dir + sep));
  if (inside.some((f) => f.hold || !f.verified || f.busy || f.kept.some((k) => !k.cargo) || f.items.some((it) => it.lastUse >= idleSince))) return null;
  if (folder.wholeBlocker() || touchedSince(folder.dir, idleSince)) return null;
  const lastUse = Math.max(0, ...inside.flatMap((f) => f.items.map((it) => it.lastUse)));
  return { kind: KIND.folder, name: folder.dir, paths: [folder.dir], bytes: treeSize(folder.dir), lastUse, folder, idleSince };
}

function candidates(list, idleSince) {
  const items = [];
  const whole = [];
  for (const folder of list.filter((f) => f.verified && !f.hold && !f.busy)) {
    if (whole.some((w) => folder.dir.startsWith(w.name + sep))) continue;
    const item = wholeFolder(folder, list, idleSince);
    if (item) whole.push(item);
    else items.push(...folder.items);
  }
  return [...whole, ...items];
}

function rowsOf(chosen, now) {
  const groups = Map.groupBy(chosen, (it) => [it.profile || it.name, it.kind, it.reason].join('|'));
  return [...groups.values()].map((group) => {
    const [first] = group;
    const days = group.map((it) => (now - it.lastUse) / MS_PER_DAY);
    return {
      project: (first.folder || first.owner.folder).project, folder: slashed(first.profile || first.name), kind: first.kind, reason: first.reason,
      count: group.length, bytes: sum(group, (it) => it.bytes), oldestDays: Math.max(...days), newestDays: Math.min(...days),
    };
  }).sort((a, b) => b.bytes - a.bytes);
}

// A whole folder is listed with what lies in it, so a reader of the preview sees more than its name.
const listed = (it) => (it.kind === KIND.folder ? [it.name, ...readdirSync(it.name).map((n) => join(it.name, n))] : it.paths).map(slashed);

const usedNow =(profile) => new Map(measure(profile, { fresh: true }).items.map((it) => [itemKey(it), it.lastUse]));

// A folder that turns out to be in use leaves the pool and the next round makes up for it from the others.
async function clearDrive(list, need, { live, os, now, deadline, idleSince, idleMs }) {
  const total = { removed: 0, bytes: 0, failed: 0, items: [], blocked: new Map() };
  let open = list;
  for (let round = 0; round < MAX_ROUNDS && Date.now() <= deadline; round += 1) {
    const taken = new Set(total.items.map((it) => it.paths[0]));
    const pool = candidates(open, idleSince).filter((it) => !taken.has(it.paths[0]));
    const chosen = chooseItems(pool, { need: need - total.bytes, now, idleMs });
    const r = await clearItems(chosen, { live, lock: os.lock, usedNow, deadline });
    total.removed += r.removed;
    total.bytes += r.bytes;
    total.failed += r.failed;
    total.items.push(...r.done);
    for (const [dir, reason] of r.blocked) total.blocked.set(dir, reason);
    open = open.filter((f) => !total.blocked.has(f.dir));
    if (!r.blocked.size) break;
  }
  return total;
}

const busyNow = (folder, { state, os }) => inUse(folder, state()) || (folder.profiles.some((p) => os.lockedNow(p.path)) ? 'cargo is compiling in it' : null);

function foldersOn(profiles, measured, ctx) {
  return [...Map.groupBy(profiles, (p) => p.folder)].map(([folder, mine]) => {
    const found = mine.map((p) => measured.get(p));
    const busy = ctx && busyNow(folder, ctx);
    return { ...folder, busy, bytes: sum(found, (m) => m.total), items: found.flatMap((m) => m.items || []), kept: found.flatMap((m) => m.kept || []) };
  });
}

function leftAlone(list, drive) {
  return list.flatMap((f) => {
    const at = { dir: slashed(f.dir), project: f.project, drive, bytes: f.bytes };
    if (f.hold) return [{ why: 'held', ...at, reason: f.hold.reason, date: f.hold.date }];
    if (!f.verified) return [{ why: 'unverified', ...at }];
    if (f.busy) return [{ why: 'busy', ...at, reason: f.busy }];
    const kept = f.kept.filter((k) => !k.cargo);
    return kept.length ? [{ why: 'kept', ...at, bytes: sum(kept, (k) => k.bytes), count: kept.length }] : [];
  });
}

export async function passDrive(profiles, ctx) {
  const { cfg, now, idle, idleSince, deadline, enforcing, trigger } = ctx;
  const drive = driveOf(profiles[0].path);
  const readAll = (fresh) => new Map(profiles.map((p) => [p, measure(p, { fresh, now })]));
  let measured = readAll(idle);
  const limits = limitState(drive, sum([...measured.values()], (m) => m.total), cfg);
  const exhausted = !idle && limits.need > 0 && now - (readDrive(drive.id).exhaustedAt || 0) < RETRY_EXHAUSTED_MS;
  const judging = idle || (enforcing && limits.need > 0 && !exhausted);
  if (judging && !idle) measured = readAll(true);
  const list = foldersOn(profiles, measured, judging ? ctx : null);
  const projects = {};
  for (const f of list) projects[f.project] = (projects[f.project] || 0) + f.bytes;
  const pool = judging ? candidates(list, idleSince) : [];
  const report = {
    ...drive, cap: limits.cap, floor: limits.floor, need: limits.need, output: sum(list, (f) => f.bytes), projects,
    clearable: sum(pool, (it) => it.bytes), cleared: 0, rows: [], ...(exhausted ? { waiting: true } : {}),
  };
  const left = leftAlone(list, drive.id);
  const tally = { removed: 0, wholeDirs: 0, bytes: 0, failed: 0 };
  const idleMs = idle ? now - idleSince : Infinity;
  if (!judging) return { report, left, tally };
  const settle = (items, bytes, failed) => {
    report.cleared = bytes;
    report.rows = rowsOf(items, now);
    Object.assign(tally, { removed: items.length, wholeDirs: items.filter((it) => it.kind === KIND.folder).length, bytes, failed });
  };
  if (!enforcing) {
    const chosen = chooseItems(pool, { need: limits.need, now, idleMs });
    settle(chosen, sum(chosen, (it) => it.bytes), 0);
    report.items = chosen.map((it) => ({ reason: it.reason, kind: it.kind, days: Math.round((now - it.lastUse) / MS_PER_DAY), bytes: it.bytes, paths: listed(it) }));
    return { report, left, tally };
  }
  const done = await clearDrive(list, limits.need, { ...ctx, idleMs });
  settle(done.items.map((it) => ({ ...it, reason: now - it.lastUse >= idleMs ? REASON.idle : REASON.limit })), done.bytes, done.failed);
  for (const [dir, reason] of done.blocked) left.push({ why: 'busy', dir: slashed(dir), drive: drive.id, reason });
  for (const p of new Set(done.items.map((it) => it.owner).filter(Boolean))) measure(p, { fresh: true, now });
  const short = Math.max(0, limits.need - done.bytes);
  const tried = Date.now() <= deadline;
  patchDrive(drive.id, { exhaustedAt: short > 0 && tried ? now : null, lastClearing: { at: new Date(now).toISOString(), trigger, removed: tally.removed, bytes: done.bytes, short } });
  return { report, left, tally };
}
