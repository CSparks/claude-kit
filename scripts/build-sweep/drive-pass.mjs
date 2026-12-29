// drive-pass.mjs — one drive's build output judged against its limits, then previewed or cleared (KIT-T2267).
//
//   limitState(drive, output, cfg) -> { ...limitsFor, over, under, need }   `need` = bytes to clear to be back at the targets
//   passDrive(profiles, ctx) -> { report, left, tally }
//     ctx = { state(), os, live, cfg, now, idle, idleSince, deadline, enforcing, trigger }   state() = guard.mjs's reads, taken once
//     report  { id, total, free, cap, floor, need, output, projects, clearable?, cleared, rows, items?, waiting?, cut?, unread?, stale? }
//             `clearable` only when something had to go; `items` (a preview only) names every path; `waiting` = nothing could be cleared
//             a moment ago, so nothing was tried; `cut` = the deadline ended it, the next run carries on; `unread` = profile folders
//             whose content is not known yet; `stale` = sizes that are the last recorded ones
//     left    [{ why: 'held'|'unverified'|'busy'|'kept', dir, drive, bytes, reason?, date?, count? }]   what stays, and why
//     tally   { removed, wholeDirs, bytes, failed }
//
// A drive within its limits loses only whole idle folders, and only on a run that asks for the idle rule. Past a limit, or once
// free space is under the level a clearing starts at, items go in prune.mjs's order. That needs the items of every folder, so while some are unread only a drive short of free space is cleared.

import { readdirSync } from 'node:fs';
import { join, sep } from 'node:path';
import { clearItems } from './clear.mjs';
import { KIND } from './inventory.mjs';
import { patchDrive, readDrive } from './ledger.mjs';
import { attempt, drivePlan } from './plan.mjs';
import { chooseItems, staleCaches } from './prune.mjs';
import { limitsFor } from './storage-config.mjs';
import { READ, measure } from './survey.mjs';

const MS_PER_MINUTE = 60 * 1000;
const MS_PER_DAY = 24 * 60 * MS_PER_MINUTE;
const RETRY_EXHAUSTED_MS = 15 * MS_PER_MINUTE;

const slashed = (p) => p.split(sep).join('/');
const sum = (list, pick) => list.reduce((n, x) => n + pick(x), 0);
const bytesOf = (items) => sum(items, (it) => it.bytes);

export function limitState(drive, output, cfg) {
  const limits = limitsFor(drive, cfg);
  const over = output > limits.cap;
  const under = drive.free < limits.startFree;
  const need = Math.max(over ? output - limits.capTarget : 0, under ? limits.freeTarget - drive.free : 0);
  const filling = output > limits.capTarget || drive.free < limits.freeTarget;
  return { ...limits, over, under, need, filling };
}

function rowsOf(chosen, now) {
  const groups = Map.groupBy(chosen, (it) => [it.profile || it.name, it.kind, it.reason].join('|'));
  return [...groups.values()].map((group) => {
    const [first] = group;
    const days = group.map((it) => (now - it.lastUse) / MS_PER_DAY);
    return {
      project: (first.folder || first.owner.folder).project, folder: slashed(first.profile || first.name), kind: first.kind, reason: first.reason,
      count: group.length, bytes: bytesOf(group), oldestDays: Math.max(...days), newestDays: Math.min(...days),
    };
  }).sort((a, b) => b.bytes - a.bytes);
}

// A whole folder is listed with what lies in it, so a reader of the preview sees more than its name.
const listed = (it) => (it.kind === KIND.folder ? [it.name, ...readdirSync(it.name).map((n) => join(it.name, n))] : it.paths).map(slashed);

// Each round clears what the plan holds oldest. An item that turned out to be used since stays, its folder is known afresh, and the
// next round makes up for it; every round tries at least one item no round tried before, so the rounds end.
async function clearDrive(plan, whole, need, { live, os, now, deadline }) {
  const total = { removed: 0, bytes: 0, failed: 0, items: [], blocked: new Map() };
  const taken = new Set();
  let chosen = whole;
  const next = () => chooseItems(plan.items(taken), { need: need - total.bytes, now });
  if (!chosen.length) chosen = next();
  while (chosen.length && Date.now() <= deadline) {
    const r = await clearItems(chosen, { live, lock: os.lock, usedNow: plan.refresh, deadline, lockHoldMs: os.lockHoldMs });
    for (const key of ['removed', 'bytes', 'failed']) total[key] += r[key];
    total.items.push(...r.done);
    for (const [dir, reason] of r.blocked) {
      total.blocked.set(dir, reason);
      taken.add(dir);
    }
    for (const it of chosen) taken.add(attempt(it));
    for (const it of r.done.filter((d) => d.kind === KIND.folder)) taken.add(it.name);
    chosen = next();
  }
  total.cut = chosen.length > 0;
  return total;
}

function leftAlone(plan, drive) {
  const busy = plan.busyFolders();
  const at = (f) => ({ dir: slashed(f.dir), project: f.project, drive, bytes: plan.output(f) });
  return plan.list.flatMap((f) => {
    if (f.hold) return [{ why: 'held', ...at(f), reason: f.hold.reason, date: f.hold.date }];
    if (!f.verified) return [{ why: 'unverified', ...at(f) }];
    const inUse = busy.find((b) => b.folder === f);
    if (inUse) return [{ why: 'busy', ...at(f), reason: inUse.reason }];
    const kept = plan.kept(f);
    return sum(kept, (k) => k.count) ? [{ why: 'kept', ...at(f), bytes: bytesOf(kept), count: sum(kept, (k) => k.count) }] : [];
  });
}

export async function passDrive(profiles, ctx) {
  const { cfg, now, idle, idleSince, deadline, enforcing, trigger, os } = ctx;
  const drive = os.driveOf(profiles[0].path);
  const plan = drivePlan(profiles, ctx);
  // Half of the time that is left, so that a clearing gets its share.
  plan.readTotals(deadline === Infinity ? deadline : (Date.now() + deadline) / 2);
  const limits = limitState(drive, plan.output(), cfg);
  const exhausted = !idle && limits.need > 0 && now - (readDrive(drive.id).exhaustedAt || 0) < RETRY_EXHAUSTED_MS;
  const clearing = limits.need > 0 && !exhausted && (idle || enforcing);
  const staleDue = limits.filling && (idle || enforcing);
  if (clearing || staleDue) plan.readItems();
  const unread = clearing ? plan.unread() : 0;
  const need = clearing && (!unread || limits.under) ? limits.need : 0;
  const whole = idle && idleSince > 0 ? plan.idleFolders().map((it) => ({ ...it, reason: 'idle' })) : [];
  const stale = staleDue ? staleCaches(plan.items(new Set(whole.map((it) => it.name))), now).map((it) => ({ ...it, reason: 'stale' })) : [];
  // What goes whatever the need; the need is filled from the rest.
  const due = [...whole, ...stale];
  const projects = {};
  for (const f of plan.list) projects[f.project] = (projects[f.project] || 0) + plan.output(f);
  const report = {
    ...drive, cap: limits.cap, floor: limits.floor, need: limits.need, output: plan.output(), projects, cleared: 0, rows: [],
    ...(clearing ? { clearable: bytesOf(plan.items()) } : {}), ...(exhausted ? { waiting: true } : {}), ...(unread ? { unread } : {}), ...(plan.stale() ? { stale: plan.stale() } : {}),
  };
  const tally = { removed: 0, wholeDirs: 0, bytes: 0, failed: 0 };
  const settle = (items, failed, cut) => {
    report.cleared = bytesOf(items);
    report.rows = rowsOf(items, now);
    if (cut || Date.now() > deadline) report.cut = true;
    Object.assign(tally, { removed: items.length, wholeDirs: items.filter((it) => it.kind === KIND.folder).length, bytes: report.cleared, failed });
  };
  if (!enforcing) {
    const gone = new Set([...whole.map((it) => it.name), ...stale.map(attempt)]);
    const chosen = need || due.length ? [...due, ...plan.confirm(() => chooseItems(plan.items(gone), { need: need - bytesOf(due), now }))] : [];
    settle(chosen, 0, false);
    report.items = chosen.map((it) => ({ reason: it.reason, kind: it.kind, days: Math.round((now - it.lastUse) / MS_PER_DAY), bytes: it.bytes, paths: listed(it) }));
    return { report, left: leftAlone(plan, drive.id), tally };
  }
  if (!need && !due.length) {
    settle([], 0, false);
    return { report, left: leftAlone(plan, drive.id), tally };
  }
  const done = await clearDrive(plan, due, need, ctx);
  settle(done.items, done.failed, done.cut);
  const left = leftAlone(plan, drive.id);
  for (const [dir, reason] of done.blocked) left.push({ why: 'busy', dir: slashed(dir), drive: drive.id, reason });
  for (const p of new Set(done.items.map((it) => it.owner).filter(Boolean))) measure(p, { level: READ.fresh, now });
  const short = Math.max(0, need - done.bytes);
  // A folder a build held for a moment may give way at the next one, so only a clearing nothing stood in the way of backs off.
  patchDrive(drive.id, { exhaustedAt: short > 0 && !report.cut && !done.blocked.size ? now : null,lastClearing: { at: new Date(now).toISOString(), trigger, removed: tally.removed, bytes: done.bytes, short } });
  return { report, left, tally };
}
