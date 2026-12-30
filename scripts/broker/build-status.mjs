#!/usr/bin/env node
// build-status.mjs — who is building on this machine (KIT-D135). Plain text: the budget, each build holding cores
// with its project directory and command, each build waiting. Run it as `builds` (bin/builds).
//
//   formatSnapshot(snapshot) -> text        node build-status.mjs [--audit]
//     each holder gets a detail line: phase (compiling / running tests), live rustc count, CPU used against cores charged,
//     who started it, its root, minutes held, and a mark when it is past the 5-minute ceiling (KIT-T1056)
//   describeHolder(hold, budget?) -> one line: pid, cores, age, root (cwd), job and phase of a hold
//   phaseText(hold) -> "running tests, 0 rustc (charged 2 of 14, using 1.9 now, live cpu 1351s)", '' without a phase
// `--audit` also lists project settings that ask for more cores than the budget (read only; build-audit.mjs).
// The readout ends with the broken crates (hooks/lib/broken-crates.mjs, KIT-T1245): which crate does not compile, since when,
// last edited by whom; `--broken` prints that section alone.
// While a build holds or waits, it also names the programs outside the budget that use many cores (outside-load.mjs).
// `--run "<command>"` runs a long command once in a process that outlives the agent's turn and `--result <id>` reads it (detached-run.mjs, KIT-T1283).
// `--cancel <id>` ends a queued or running run of the caller's own session (detached-cancel.mjs, KIT-T2529).
// `--wait <file>` blocks once until no build compiles that file (build-wait.mjs, KIT-T1142); an edit needs none, it waits by itself.
// `--ended [N]` lists the last N ended runs (ended-runs.mjs, KIT-T2542).
// `--log [<project>] [--since 2h] [--failed]` reads the build log back (rust/crates/kit-build/src/log_reader.rs).
// `--help` / `-h` prints every form (BUILDS_HELP, KIT-T1687).

import { isMain } from '../is-main.mjs';
import { liveHolds, snapshot } from './build-slot-store.mjs';
import { auditProjects, formatAudit } from './build-audit.mjs';
import { isLongHold } from './build-grant.mjs';
import { describeUnreadable } from './half-written.mjs';

const MS_PER_SECOND = 1000;
const age = (ts) => `${Math.max(0, Math.round((Date.now() - Date.parse(ts)) / MS_PER_SECOND))}s`;
const cores = (n) => `${String(n).padStart(2)} cores`;

const PHASE_NAME = { compiling: 'compiling', running: 'running tests', starting: 'starting' };
const MS_PER_MINUTE = 60000;
const minutesHeld = (ts) => Math.floor((Date.now() - Date.parse(ts)) / MS_PER_MINUTE);
const cpuSeconds = (ms) => `${Math.round(ms / MS_PER_SECOND)}s`;

/** Phase, live rustc count, CPU used against cores charged: what a holder is doing with its cores. */
export function phaseText(hold) {
  if (!hold.phase) return '';
  const charged = `charged ${hold.jobs} of ${hold.full ?? hold.jobs}`;
  const using = hold.cores === undefined ? '' : `, using ${hold.cores.toFixed(1)} now`;
  const cpu = hold.cpuMs === undefined ? '' : `, live cpu ${cpuSeconds(hold.cpuMs)}`;
  return `${PHASE_NAME[hold.phase] || hold.phase}, ${hold.rustc ?? 0} rustc (${charged}${using}${cpu})`;
}

/** One line a coordinator can relay: who holds cores, from which root, for how long. */
export function describeHolder(hold, budget = 0) {
  if (hold.unreadable) return `held by ${describeUnreadable(hold)}`;
  const job = String(hold.label).startsWith(`${hold.cwd}: `) ? String(hold.label).slice(String(hold.cwd).length + 2) : hold.label;
  const doing = phaseText(hold);
  return `held by pid ${hold.pid} on ${hold.jobs ?? budget} cores for ${age(hold.ts)}, root ${hold.cwd}, job ${job}${doing ? `, ${doing}` : ''}`;
}

function detailLine(hold) {
  const parts = [phaseText(hold), hold.by && `started by ${hold.by}`, hold.cwd && `root ${hold.cwd}`, `held ${minutesHeld(hold.ts)} min`, isLongHold(hold) && 'PAST THE 5-MINUTE CEILING'];
  return `    ${parts.filter(Boolean).join('; ')}`;
}

export function formatSnapshot({ physical, reserve, full, budget, game, holds, waiting }) {
  const held = holds.reduce((n, h) => n + (Number(h.jobs) || budget), 0);
  const lines = [`build budget: ${budget} of ${physical} cores (${reserve} always free)${game ? `; a game is running, builds yield ${full - budget} of ${full}` : ''}`];
  lines.push(holds.length ? `building ${held}/${budget} cores:` : 'building: nobody');
  for (const h of holds) {
    if (h.unreadable) lines.push(`  ${cores(budget)}  ${describeUnreadable(h)}`);
    else lines.push(`  ${cores(h.jobs ?? budget)}  pid ${h.pid}  ${age(h.ts)}  ${h.label}`, detailLine(h));
  }
  lines.push(waiting.length ? `waiting ${waiting.length}:` : 'waiting: nobody');
  for (const w of waiting) lines.push(`  want ${Math.min(Number(w.jobs) || budget, budget)}  pid ${w.pid}  ${age(w.ts)}  ${w.label}${w.reason ? `  -- waits for ${w.reason}` : ''}`);
  return lines.join('\n');
}

if (isMain(import.meta.url)) {
  if (process.argv.includes('--help') || process.argv.includes('-h')) {
    const { BUILDS_HELP } = await import('../../hooks/lib/builds-run-usage.mjs');
    console.log(BUILDS_HELP.join('\n'));
    process.exit(0);
  }
  if (['--run', '--result', '--cancel'].some((verb) => process.argv.includes(verb))) {
    const { runCli } = await import('./detached-run.mjs');
    process.exit(await runCli(process.argv.slice(2)));
  }
  if (process.argv.includes('--ended')) {
    const { runEnded } = await import('./ended-runs.mjs');
    process.exit(runEnded(process.argv.slice(2)));
  }
  if (process.argv.includes('--log')) {
    const [{ spawnSync }, { RUST_RUNNER }] = await Promise.all([import('node:child_process'), import('./build-env.mjs')]);
    const read = spawnSync(RUST_RUNNER, ['log', ...process.argv.slice(2).filter((arg) => arg !== '--log')], { stdio: 'inherit', windowsHide: true });
    if (read.error) console.error(`builds --log: its reader did not start: ${read.error.message} (${RUST_RUNNER})`);
    process.exit(read.status ?? 1);
  }
  if (process.argv.includes('--wait')) {
    const { runWait } = await import('./build-wait.mjs');
    process.exit(await runWait(process.argv.slice(2)));
  }
  const { brokenLines, readBroken } = await import('../../hooks/lib/broken-crates.mjs');
  if (process.argv.includes('--broken')) {
    console.log(brokenLines(readBroken()).join('\n'));
    process.exit(0);
  }
  const snap = snapshot();
  const { folderHolders } = await import('./build-folder-queue.mjs');
  const folders = folderHolders().map((h) => `build folder ${h.dir} held by run ${h.run} (pid ${h.pid}, ${age(h.ts)})`);
  const { outsideLines, sampleOutside } = await import('./outside-load.mjs');
  const busy = snap.holds.length || snap.waiting.length;
  const ownPids = () => [...snap.holds, ...liveHolds()].map((h) => h.pid).filter(Number.isInteger);
  const outside = busy ? outsideLines(sampleOutside({ ownPids })) : [];
  console.log([formatSnapshot(snap), ...outside, ...folders, ...brokenLines(readBroken())].join('\n'));
  if (process.argv.includes('--audit')) console.log(`\n${formatAudit(auditProjects(snap.budget))}`);
}
