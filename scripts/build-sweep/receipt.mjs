// receipt.mjs — a sweep's printed receipt and the one-line-per-run log the session-start line reads (KIT-T636, KIT-T2267).
//
//   sweepHome()          -> directory of the log, the hold list, the limits and the ledger (default ~/.claude, CLAUDE_KIT_SWEEP_HOME moves it)
//   appendReceipt(r)     -> writes r as one JSON line without its per-path list (best-effort)
//   lastReceipt()        -> the newest logged receipt, or null
//   formatReceipt(r)     -> printable lines, by drive and project with sizes and reasons
//   unverifiedAlerts(r)  -> alert lines for the unverified build folders of r over UNVERIFIED_ALERT_BYTES (KIT-T911)

import { appendFileSync, existsSync, mkdirSync, readFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { join } from 'node:path';

const GIB = 1024 ** 3;
export const UNVERIFIED_ALERT_BYTES = 10 * GIB;

export const sweepHome = () => process.env.CLAUDE_KIT_SWEEP_HOME || join(homedir(), '.claude');
export const logPath = () => join(sweepHome(), 'build-sweep.log');

export const gb = (bytes) => (bytes / GIB).toFixed(1);

export function appendReceipt(receipt) {
  try {
    mkdirSync(sweepHome(), { recursive: true });
    const drives = receipt.drives.map(({ items, ...d }) => d);
    appendFileSync(logPath(), `${JSON.stringify({ ...receipt, drives })}\n`);
  } catch {
    /* the log is best-effort */
  }
}

export function lastReceipt() {
  try {
    if (!existsSync(logPath())) return null;
    const lines = readFileSync(logPath(), 'utf8').split('\n').filter(Boolean);
    return lines.length ? JSON.parse(lines[lines.length - 1]) : null;
  } catch {
    return null;
  }
}

export function unverifiedAlerts(r) {
  return (r?.unverifiedDirs || [])
    .filter((u) => u.bytes >= UNVERIFIED_ALERT_BYTES)
    .map((u) => `BUILD DIR NEVER SWEPT: ${u.dir} holds ${gb(u.bytes)} GB and has no cargo signature (CACHEDIR.TAG), so the sweep leaves it alone. Check it, then clear or tag it by hand.`);
}

const KIND_NAME = { incremental: 'incremental sessions', test: 'test programs', unit: 'compiled units', folder: 'whole idle folder' };
const REASON_NAME = { idle: 'unused past the idle limit', stale: 'compile cache unused for over a day, on a drive that is filling',limit: 'least recently used, to get the drive back within its limits' };

function used(row) {
  const from = Math.floor(row.newestDays);
  const to = Math.floor(row.oldestDays);
  return from === to ? `last used ${to}d ago` : `last used ${from}-${to}d ago`;
}

function driveLines(d, dryRun) {
  const state = d.need > 0 ? `needs ${gb(d.need)} GB cleared` : 'within its limits';
  const lines = [
    `${d.id} ${gb(d.free)} GB free of ${gb(d.total)} (floor ${gb(d.floor)}); build output ${gb(d.output)} GB (cap ${gb(d.cap)}); ${state}`,
    `  ${dryRun ? 'would clear' : 'cleared'} ${gb(d.cleared)} GB${d.clearable === undefined ? '' : ` of ${gb(d.clearable)} GB clearable`}${d.waiting ? '; nothing more could be cleared a moment ago, not tried again yet' : ''}`,
  ];
  if (d.cut) lines.push('  stopped at its time limit; the next run carries on from here');
  if (d.unread) lines.push(`  ${d.unread} profile folder(s) not read yet${d.free < d.floor ? '' : ', so nothing goes for the cap until they are'}`);
  if (d.stale) lines.push(`  ${d.stale} size(s) as last recorded, the folders were built into since`);
  for (const [project, bytes] of Object.entries(d.projects).sort((a, b) => b[1] - a[1])) {
    lines.push(`  ${project}: ${gb(bytes)} GB`);
    for (const r of d.rows.filter((x) => x.project === project)) {
      lines.push(`    ${dryRun ? 'would remove' : 'removed'} ${gb(r.bytes)} GB, ${r.count} ${KIND_NAME[r.kind]}, ${used(r)}: ${REASON_NAME[r.reason]} (${r.folder})`);
    }
  }
  return lines;
}

// Said by every run that did not look everywhere for build folders.
function lookedLine({ walked, lookedFor }) {
  if (walked || !lookedFor) return [];
  const { never, oldest } = lookedFor;
  const when = oldest ? new Date(oldest).toISOString().slice(0, 16).replace('T', ' ') + ' UTC' : 'no date recorded';
  const why = walked === undefined ? 'this run did not look for new build folders (--walk does)' : 'this run looked for new build folders until its time was up';
  return [`${why}: any made since the last look may be missing; last look: ${when}${never ? `, ${never} project folder(s) not looked in yet` : ''}`];
}

export function formatReceipt(r) {
  if (r.busy) return ['build-sweep: another sweep is running, nothing done'];
  const lines = [
    `build-sweep ${r.dryRun ? '(nothing deleted) ' : ''}${r.root}: ${r.buildDirs} build folder(s), ${r.profiles} profile folder(s)`,
    `${r.dryRun ? 'would remove' : 'removed'} ${r.removed} item(s), ${gb(r.bytes)} GB${r.wholeDirs ? `, ${r.wholeDirs} of them whole idle folders` : ''}${r.failed ? `, ${r.failed} failed` : ''}`,
    ...lookedLine(r),
    ...r.drives.flatMap((d) => driveLines(d, r.dryRun)),
  ];
  for (const h of r.held) lines.push(`on hold, never touched: ${h.dir} ${gb(h.bytes)} GB${h.reason ? ` (${h.reason}${h.date ? `, ${h.date}` : ''})` : ''}`);
  for (const u of r.unverifiedDirs) lines.push(`unverified, never touched: ${u.dir} ${gb(u.bytes)} GB, no cargo signature`);
  for (const k of r.kept) lines.push(`kept: ${gb(k.bytes)} GB in ${k.count} file(s) of ${k.dir} that no cargo record claims (programs copied there by hand look the same as cargo's)`);
  for (const s of r.skipped) lines.push(`skipped ${s.repo}: ${s.reason}`);
  return lines;
}
