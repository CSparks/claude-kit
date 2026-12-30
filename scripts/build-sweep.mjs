#!/usr/bin/env node
// build-sweep.mjs — keeps cargo build output within each drive's limits (KIT-D214, KIT-T636, KIT-T2267). Windows and macOS.
//
//   node scripts/build-sweep.mjs --status                 per drive: cap, floor, free space, output by project, last clearing
//   node scripts/build-sweep.mjs [root...] [--dry-run] [--walk] [--json] [--list <file>]
//        one full pass: whole non-primary build folders nobody used for two weeks and, on a drive past a limit, least recently used
//        output until it is within its limits. --dry-run deletes nothing; --walk looks for build folders on the disk first; --list
//        writes every path with its reason. Every run ends within minutes and the next one carries on
//   node scripts/build-sweep.mjs --install | --uninstall  the scheduled job (Task Scheduler or launchd)
//   --daily-suite (the job, every day at 3:30): a full pass with a walk. --scheduled, for an hourly job: that once a night, else --check.
//   --check: only drives past a limit. --after-build <folder>: the same, once that build folder is recorded (the build shim).
//
// Nothing is deleted unless "mode" is "enforce" in the machine's limits file (build-sweep/storage-config.mjs). roots default to the
// folder most registered projects share, and each project outside it.

import { writeFileSync } from 'node:fs';
import { constants, setPriority } from 'node:os';
import { resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { isMain } from './is-main.mjs';
import { buildDirAt } from './build-sweep/discover.mjs';
import { readNote, rememberFolder, writeNote } from './build-sweep/ledger.mjs';
import { appendReceipt, formatReceipt } from './build-sweep/receipt.mjs';
import { devRoot, excludedRoots, scanRoots } from './build-sweep/roots.mjs';
import { installSchedule, uninstallSchedule } from './build-sweep/schedule.mjs';
import { statusLines } from './build-sweep/status.mjs';
import { sweep } from './build-sweep/sweep.mjs';
import { within } from './build-sweep/guard.mjs';

export { devRoot };

const SELF = fileURLToPath(import.meta.url);
const MS_PER_MINUTE = 60 * 1000;
const MS_PER_HOUR = 60 * MS_PER_MINUTE;
// One minute under the five of KIT-D104: the folder in hand is finished after it.
const TIME_LIMIT_MS = 4 * MS_PER_MINUTE;
const NIGHTLY ='nightly';
const NIGHT_HOURS = [2, 3, 4, 5, 6];
const NIGHTLY_GAP_MS = 20 * MS_PER_HOUR;
const NIGHTLY_OVERDUE_MS = 30 * MS_PER_HOUR;
const WITH_VALUE = new Set(['--list', '--after-build']);
const SWITCHES = new Set(['--status', '--dry-run', '--walk', '--json', '--install', '--uninstall', '--scheduled', '--daily-suite', '--check', '--help']);
const USAGE = `usage: node scripts/build-sweep.mjs [root...] ${[...SWITCHES, ...WITH_VALUE].join(' ')}`;

/** Is the once-a-night full pass due? At night when the last was not tonight, or at any hour when it is overdue. */
export function nightlyDue(last, now = new Date()) {
  const gap = now.getTime() - (last || 0);
  return gap >= NIGHTLY_OVERDUE_MS || (gap >= NIGHTLY_GAP_MS && NIGHT_HOURS.includes(now.getHours()));
}

function parse(argv) {
  const flags = new Map();
  const roots = [];
  for (let i = 0; i < argv.length; i += 1) {
    if (WITH_VALUE.has(argv[i])) flags.set(argv[i], argv[i += 1]);
    else if (argv[i].startsWith('--')) flags.set(argv[i], true);
    else roots.push(resolve(argv[i]));
  }
  return { flags, roots };
}

function modeOf(flags) {
  if (flags.has('--after-build')) return { trigger: 'after-build', idle: false };
  if (flags.has('--check')) return { trigger: 'check', idle: false };
  const job = flags.has('--daily-suite') || flags.has('--scheduled');
  if (!job) return { trigger: 'manual', idle: true, walk: flags.has('--walk') };
  if (!flags.has('--daily-suite') && !nightlyDue(readNote(NIGHTLY)?.at)) return { trigger: 'check', idle: false };
  return { trigger: NIGHTLY, idle: true, walk: true };
}

async function main(argv) {
  const { flags, roots: named } = parse(argv);
  const unknown = argv.filter((arg) => arg.startsWith('-') && !SWITCHES.has(arg) && !WITH_VALUE.has(arg));
  if (unknown.length) {
    console.error(`build-sweep: unknown ${unknown.join(' ')}, nothing done\n${USAGE}`);
    return 2;
  }
  if (flags.has('--help')) {
    console.log(USAGE);
    return 0;
  }
  if (flags.has('--status')) {
    console.log(statusLines().join('\n'));
    return 0;
  }
  if (flags.has('--install')) {
    const { name, next } = installSchedule(SELF);
    console.log(`installed scheduled task "${name}"; next run ${next}`);
    return 0;
  }
  if (flags.has('--uninstall')) {
    console.log(uninstallSchedule() ? 'scheduled task removed' : 'no scheduled task to remove');
    return 0;
  }
  const excluded = excludedRoots();
  const built = flags.get('--after-build');
  if (built) {
    if (excluded.some((e) => within(built, e)) || !buildDirAt(resolve(built))?.cargo) return 0;
    rememberFolder(built);
  }
  const roots = named.length ? named : scanRoots();
  if (!roots.length) {
    console.error('build-sweep: no root given and the registry has no projects');
    return 1;
  }
  const mode = modeOf(flags);
  if (mode.trigger !== 'manual') setPriority(constants.priority.PRIORITY_BELOW_NORMAL);
  const receipt = await sweep({ roots, excluded, dryRun: flags.has('--dry-run'), deadlineMs: TIME_LIMIT_MS, ...mode });
  if (mode.trigger === NIGHTLY && !receipt.busy) writeNote(NIGHTLY, { at: Date.now() });
  if (!flags.has('--dry-run') && !receipt.busy && (mode.idle || receipt.removed)) appendReceipt(receipt);
  if (flags.has('--list')) writeFileSync(flags.get('--list'), `${receipt.drives.flatMap((d) => (d.items || []).map((it) => [d.id, it.reason, it.kind, `${it.days}d`, it.bytes, ...it.paths].join('\t'))).join('\n')}\n`);
  console.log(flags.has('--json') ? JSON.stringify(receipt) : formatReceipt(receipt).join('\n'));
  if (flags.has('--daily-suite') && !flags.has('--json')) console.log('daily suite: off, full suites run only in a dire situation (KIT-D209)');
  return 0;
}

if (isMain(import.meta.url)) process.exitCode = await main(process.argv.slice(2));
