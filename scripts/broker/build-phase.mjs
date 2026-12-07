// build-phase.mjs — a hold covers compilation, not the tests that follow it (KIT-T1056). While a held build compiles it
// keeps the cores it was granted. Once its process tree has no compiler for SETTLE_MS and a test process runs, the hold
// shrinks to what the tests use (measured CPU, at least RUN_MIN_CORES) and waiting builds are granted the rest. A compiler
// that reappears (the next test target builds) grows the hold back to the grant at once. A hold that compiles but uses under
// half of its charge for UNDERUSE_MS (a single-threaded link, a wait on the folder's cargo lock) shrinks to what it uses,
// at least COMPILE_MIN_CORES, and grows back into the cores that are free once it uses most of the charge again (KIT-T1789;
// `shrinkCompile` false, the `full` width switch, keeps the grant). Every poll also writes the phase,
// the live compiler count and the CPU the tree used into the hold, which `builds` prints.
//
//   phaseWatch({ slot, pid, tests?, list?, now?, pollMs?, settleMs?, shrinkCompile?, room? }) -> { poll() }
//     room() -> cores of the budget not charged to any hold (growth is bounded by it)
//     slot: an acquired slot (update(patch), granted); pid: the build's root process. poll() is cheap between samples and
//     never throws: a failed sample is written to stderr once.
//     tests: the command has a run phase (classify().tests). A build with none (build, check, clippy, doc) never enters the
//     `running` phase: a helper process between compiler steps is no test, and the write guard stops holding a `running`
//     build's sources (KIT-T1222).
//   readPhase(tree) -> { compiling, rustc, testing, cpuMs }   what a process tree is doing
//   chargeFor(cores, granted) -> cores a running-tests hold is charged

import { listProcesses } from './build-contention.mjs';
import { cpuByPid, cpuGain, isCompiler, treeOf } from './build-progress.mjs';
import { widthMode } from './build-width.mjs';

export const RUN_MIN_CORES = 2;
export const COMPILE_MIN_CORES = 2;
const UNDERUSE_RATIO = 0.5;
const UNDERUSE_MS = 20000;
const GROW_RATIO = 0.75;
const SHRINK_MARGIN = 1.5;
export const SETTLE_MS = 10000;
export const PHASE_POLL_MS = 5000;
const RUSTC = /^(rustc|rustdoc|clippy-driver)(\.exe)?$/i;
const INFRA = /^(cargo|cargo-nextest|nextest|rustup|node|cmd|conhost|sh|bash|powershell|pwsh|git|cl|mspdbsrv)(\.exe)?$/i;

export function readPhase(tree) {
  return {
    compiling: tree.some(isCompiler),
    rustc: tree.filter((r) => RUSTC.test(r.name || '')).length,
    testing: tree.some((r) => !isCompiler(r) && !INFRA.test(r.name || '')),
    cpuMs: tree.reduce((n, r) => n + (r.cpuMs || 0), 0),
  };
}

export const chargeFor = (cores, granted) => Math.min(granted, Math.max(RUN_MIN_CORES, Math.ceil(cores)));

/** The charge of a compiling hold: it shrinks when the build uses far less than it is charged, and grows back into free cores. */
export function compileWatch({ granted, room, now }) {
  let charge = granted;
  let idleSince = null;
  return {
    reset() { charge = granted; idleSince = null; },
    charge(cores, at = now()) {
      if (charge < granted && cores >= charge * GROW_RATIO) {
        idleSince = null;
        charge = Math.min(granted, charge + Math.max(0, room()));
      } else if (charge > COMPILE_MIN_CORES && cores < charge * UNDERUSE_RATIO) {
        idleSince ??= at;
        if (at - idleSince >= UNDERUSE_MS) { charge = Math.min(granted, Math.max(COMPILE_MIN_CORES, Math.ceil(cores * SHRINK_MARGIN))); idleSince = null; }
      } else idleSince = null;
      return charge;
    },
  };
}

export function phaseWatch({ slot, pid, tests = true, list = listProcesses, now = Date.now, pollMs = PHASE_POLL_MS, settleMs = SETTLE_MS, shrinkCompile = widthMode() === 'scope', room = () => Infinity }) {
  let next = 0;
  let quietSince = null;
  let compile = compileWatch({ granted: slot.granted, room, now });
  let phase = '';
  let before = new Map();
  let beforeAt = 0;
  let reported = false;
  function sample() {
    const at = now();
    if (at < next) return;
    next = at + pollMs;
    const tree = treeOf(list(), pid);
    if (!tree.length) return;
    const seen = readPhase(tree);
    const cores = beforeAt ? cpuGain(before, tree) / (at - beforeAt) : 0;
    before = cpuByPid(tree);
    beforeAt = at;
    if (seen.compiling) {
      quietSince = null;
      if (phase !== 'compiling') compile.reset();
      phase = 'compiling';
      const jobs = shrinkCompile ? compile.charge(cores, at) : slot.granted;
      slot.update({ phase: 'compiling', rustc: seen.rustc, cpuMs: seen.cpuMs, cores, jobs });
    } else if (seen.testing && tests) {
      quietSince ??= at;
      if (at - quietSince >= settleMs) { phase = 'running'; slot.update({ phase: 'running', rustc: 0, cpuMs: seen.cpuMs, cores, jobs: chargeFor(cores, slot.granted) }); }
    }
  }
  return {
    // The watcher only observes the build: a failed sample is reported once and never reaches the build's process.
    poll() {
      try { sample(); } catch (error) {
        if (reported) return;
        reported = true;
        process.stderr.write(`[build-budget] phase poll failed, the build continues: ${error?.message || error}\n`);
      }
    },
  };
}
