// build-phase.mjs — a hold covers compilation, not the tests that follow it (KIT-T1056). While a held build compiles it
// keeps the cores it was granted. Once its process tree has no compiler for SETTLE_MS and a test process runs, the hold
// shrinks to what the tests use (measured CPU, at least RUN_MIN_CORES) and waiting builds are granted the rest. A compiler
// that reappears (the next test target builds) grows the hold back to the grant at once. A compiling hold follows its use
// (compileWatch): within WINDOW_MS its charge is the larger of its live compiler count and its average CPU use with a margin,
// never under compileFloor (a quarter of the grant, which bounds what a job can fan out into beside the cores it gave up), and
// it grows back only into the cores that are free (KIT-T1789, KIT-T1808; `shrinkCompile` false, the `full` width switch, keeps the
// grant). Every poll also writes the phase,
// the live compiler count and the CPU the tree used into the hold, which `builds` prints.
//
//   phaseWatch({ slot, pid, tests?, list?, now?, pollMs?, settleMs?, shrinkCompile?, room?, stretch? }) -> { poll() }
//     room() -> cores of the budget not charged to any hold (growth is bounded by it)
//     stretch { ceiling, waiting(), grow(cores) } lets a compile grow past its grant (widthWhileRunning)
//     slot: an acquired slot (update(patch), granted); pid: the build's root process. poll() is cheap between samples and
//     never throws: a failed sample is written to stderr once.
//     tests: the command has a run phase (classify().tests). A build with none (build, check, clippy, doc) never enters the
//     `running` phase: a helper process between compiler steps is no test, and the write guard stops holding a `running`
//     build's sources (KIT-T1222).
//   readPhase(tree) -> { compiling, rustc, testing, cpuMs }   what a process tree is doing
//   chargeFor(cores, granted) -> cores a running-tests hold is charged

import { listProcesses } from './build-contention.mjs';
import { MIN_ELASTIC_GRANT } from './build-grant.mjs';
import { cpuByPid, cpuGain, isCompiler, treeOf } from './build-progress.mjs';
import { widthMode } from './build-width.mjs';

export const RUN_MIN_CORES = 2;
export const COMPILE_MIN_CORES = 2;
const WINDOW_MS = 20000;
const SAMPLE_SLACK_MS = 5000;
const FANOUT_SHARE = 0.25;
const SHRINK_MARGIN = 1.5;
export const SETTLE_MS = 10000;
export const PHASE_POLL_MS = 5000;
const RUSTC = /^(rustc|rustdoc|clippy-driver)(\.exe)?$/i;
const BUILD_SCRIPT = /^build[-_]script/i;
const INFRA =/^(cargo|cargo-nextest|nextest|rustup|node|cmd|conhost|sh|bash|powershell|pwsh|git|cl|mspdbsrv)(\.exe)?$/i;

export function readPhase(tree) {
  return {
    compiling: tree.some(isCompiler),
    rustc: tree.filter((r) => RUSTC.test(r.name || '')).length,
    // The compilers and build scripts at work, each on a job token.
    jobs: tree.filter((r) => RUSTC.test(r.name || '') || BUILD_SCRIPT.test(r.name || '')).length,
    testing: tree.some((r) => !isCompiler(r) && !INFRA.test(r.name || '')),
    cpuMs: tree.reduce((n, r) => n + (r.cpuMs || 0), 0),
  };
}

export const chargeFor = (cores, granted) => Math.min(granted, Math.max(RUN_MIN_CORES, Math.ceil(cores)));

/** The least a shrunk compile is charged: a quarter of its grant, so the cores it can still fan out into stay bounded. */
export const compileFloor = (granted) => Math.min(granted, Math.max(COMPILE_MIN_CORES, Math.ceil(granted * FANOUT_SHARE)));

/**
 * The charge of a compiling hold (KIT-T1789, KIT-T1808): it follows what the build uses. The use is the CPU averaged over the
 * last WINDOW_MS (a link burst or a lull in one poll decides nothing), the charge is the larger of the live compiler count and
 * the average use with a margin, never under compileFloor and never over the grant. Once the window is full the charge drops to
 * that; when the compiler count or the current use passes the charge, it grows, but only by the cores that are free.
 */
export function compileWatch({ granted, room, now }) {
  let floor = compileFloor(granted);
  let charge = granted;
  let samples = [];
  const clamp = (n) => Math.min(granted, Math.max(floor, Math.ceil(n)));
  const average = (at) => {
    const span = at - samples[0].at;
    const area = samples.slice(1).reduce((sum, s, i) => sum + s.cores * (s.at - samples[i].at), 0);
    return { span, mean: span > 0 ? area / span : 0 };
  };
  return {
    // Cores the grant gains are charged at once.
    widen(next) {
      charge += next - granted;
      granted = next;
      floor = compileFloor(next);
    },
    reset() { charge = granted; samples = []; },
    charge(cores, at = now(), rustc = 0) {
      samples = [...samples.filter((s) => at - s.at <= WINDOW_MS), { at, cores }];
      const needed = clamp(Math.max(rustc, cores));
      if (needed > charge) return (charge = Math.min(needed, charge + Math.max(0, room())));
      const { span, mean } = average(at);
      if (span >= WINDOW_MS - SAMPLE_SLACK_MS) charge = Math.min(charge, clamp(Math.max(rustc, mean * SHRINK_MARGIN)));
      return charge;
    },
  };
}

/**
 * How wide a build that can grow goes next. One that keeps all its cores busy, while no build waits for cores, takes the
 * free ones up to `ceiling`, leaving enough for a newcomer to start. It never narrows.
 */
export function widthWhileRunning({ width, ceiling, busy, waiting, room }) {
  if (busy < width || width >= ceiling || waiting()) return width;
  return Math.min(ceiling, width + Math.max(0, room() - MIN_ELASTIC_GRANT));
}

export function phaseWatch({ slot, pid, tests = true, list = listProcesses, now = Date.now, pollMs = PHASE_POLL_MS, settleMs = SETTLE_MS, shrinkCompile = widthMode() === 'scope', room = () => Infinity, stretch = null }) {
  let next = 0;
  let quietSince = null;
  let width = slot.granted;
  let compile = compileWatch({ granted: width, room, now });
  // `stretch` is { ceiling, waiting(), grow(cores) }, for a build whose job tokens the runner holds.
  function widen(busy) {
    const wider = widthWhileRunning({ width, ceiling: stretch.ceiling, busy, waiting: stretch.waiting, room });
    if (wider === width) return;
    width = wider;
    compile.widen(width);
    stretch.grow(width);
  }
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
      if (stretch) widen(Math.max(seen.jobs, Math.ceil(cores)));
      const jobs = shrinkCompile ? compile.charge(cores, at, seen.rustc) : width;
      slot.update({ phase: 'compiling', rustc: seen.rustc, cpuMs: seen.cpuMs, cores, jobs, ...(stretch ? { full: width } : {}) });
    } else if (seen.testing && tests) {
      quietSince ??= at;
      if (at - quietSince >= settleMs) { phase = 'running'; slot.update({ phase: 'running', rustc: 0, cpuMs: seen.cpuMs, cores, jobs: chargeFor(cores, width) }); }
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
