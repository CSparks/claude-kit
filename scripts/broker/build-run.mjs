#!/usr/bin/env node
// build-run.mjs — run a build tool under the machine build budget (KIT-D135). The shims in bin/build-shims
// (cargo, cargo-nextest, cargo-ndk) call it: `node build-run.mjs <tool> <args...>`.
//
// A compiling invocation takes cores from the one budget every project shares (build-slot.mjs), starting on what
// is free once a few cores are, or queues in arrival order. The tool then runs with every parallelism setting
// (-j, CARGO_BUILD_JOBS, RUST_TEST_THREADS, NEXTEST_TEST_THREADS) cut to the cores it holds, its whole process tree at
// lowered CPU priority (lower still while a game runs). A program `cargo run` starts is not a build: the hold ends when
// it starts, and on Windows it gets the priority the build was called with.
// A `cargo clean` of a folder another live writer uses is refused (clean-guard.mjs, KIT-T2222).
// Anything else that does not compile, and a tool started by a build that already holds cores (CLAUDE_KIT_BUILD_HELD),
// runs untouched. A build queued past MAX_WAIT_S exits EXIT_QUEUED with one line naming who holds the cores, from which
// root and for how long, then the readout; never waits in silence. A held build that reaches its test run phase has its hold shrunk to what the tests use
// (build-phase.mjs), so the cores it no longer compiles on go to the next build; a `cargo test` also switches the phase at
// cargo's own `Running <binary>` and `Doc-tests` lines (test-run-phase.mjs, KIT-T1673), and on Windows a `cargo test` or `cargo run`
// starts each binary as a copy so another writer's relink of it is never locked out (test-exe-copy.mjs, KIT-T1677, KIT-T1709). The hold records the paths the build
// compiles (cargo-scope-dirs.mjs) and the agent that started it (CLAUDE_KIT_BUILD_WRITER), so another agent's write into
// them while it compiles is refused (KIT-T1114). A build takes its hold only after another writer's edit that was
// under way when it asked has had START_WAIT_S to land (write-window.mjs, KIT-T1175, KIT-D236). A build asks for the cores it can use, not its cargo
// config's width (an explicit -j is honoured as written), and builds of one target folder take turns uncharged (build-width.mjs, build-wait-reason.mjs, KIT-T1789;
// CLAUDE_KIT_BUILD_WIDTH=full restores the old behaviour). Once it holds its cores and before cargo starts, a gated build gives
// every source file whose content differs from the target folder's last build a fresh mtime (content-align.mjs, KIT-T2134), so
// cargo never links a binary built from other source: cargo frees a crate by mtime alone. A build whose drive is under its
// free-space floor is not started, one that would fill the drive is stopped, and each build's output is measured after it
// (build-sweep/shim-gate.mjs, KIT-T2267). A build of test files or examples first compiles those of the queued builds that differ
// from it in nothing else (merge-queued.mjs; CLAUDE_KIT_BUILD_MERGE=off or "merge": "off" in the budget config ends that).
// A project whose "runner" in the budget config is "rust" has its cargo calls carried out by kit-build (rust/crates/kit-build),
// which shares these tickets and holds; without that program they run here and the build log says so.

import { spawn } from 'node:child_process';
import { appendFileSync, existsSync, mkdirSync, readFileSync } from 'node:fs';
import { availableParallelism, constants, getPriority, setPriority } from 'node:os';
import { basename, dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { isMain } from '../is-main.mjs';
import { stateDir } from '../../hooks/lib/reap-state.mjs';
import { WRITER_ENV } from '../../hooks/lib/writer-env.mjs';
import { budgetConfigPath } from './build-budget.mjs';
import { acquireBuildSlot } from './build-slot.mjs';
import { kindOf } from './slot-order.mjs';
import { classify, namedSub, shownArgs } from './build-classify.mjs';
import { killTree } from './children.mjs';
import { alignSources } from './content-align.mjs';
import { describeHolder, formatSnapshot } from './build-status.mjs';
import { freeCores, grantTurn, limits, liveTicketRecords, queueDir, snapshot } from './build-slot-store.mjs';
import { parkedOn } from './build-window-gate.mjs';
import { markServed, mergeMode, mergeRequest, mergedCall, notServed, runMerged } from './merge-queued.mjs';
import { targetDirOf, targetIsCold, widthFor, widthMode } from './build-width.mjs';
import { missingDependencies } from './to-compile.mjs';
import { buildsWait, openJobPool } from './job-pool.mjs';
import { PHASE_POLL_MS, phaseWatch } from './build-phase.mjs';
import { HELD_ENV, RUST_RUNNER, heldEnv } from './build-env.mjs';
import { cargoConfigJobs } from './cargo-config-jobs.mjs';
import { clampJobs, requestedJobs } from './jobs-flags.mjs';
import { compiledScope } from './cargo-scope-dirs.mjs';
import { targetSelection } from './cargo-targets.mjs';
import { foreignTarget, foreignTargetText } from './target-owner.mjs';
import { workspaceArgs } from './cargo-metadata-read.mjs';
import { shimConfigWarnings } from './manifest-config.mjs';
import { START_WAIT_S } from './write-window.mjs';
import { watchTestOutput } from './test-run-phase.mjs';
import { COPY_RUNNER_SUBS, PROGRAM_PRIORITY_ENV, withCopyRunner } from './test-exe-copy.mjs';
import { EXIT_QUEUED, clearWaiting, markWaiting, notBuiltLine, noteGiveUp, queuedGiveUpLine } from './queue-timeout.mjs';
import { MAX_DEPTH, deeper, findReal as findRealTool, shimDepth } from './shim-path.mjs';

const EXIT_NOT_FOUND = 127;
const EXIT_NOT_STARTED = 126;
const EXIT_REFUSED = 64;
const DEFAULT_MAX_WAIT_S = 280;
const LABEL_CHARS = 100;
const SHIM_DIR = resolve(dirname(fileURLToPath(import.meta.url)), '..', '..', 'bin', 'build-shims');
const KIT_ROOT = resolve(SHIM_DIR, '..', '..');
const PROGRAM_STARTED = /^\s*Running `/;
// The hold phases the write guard reads (build-write-hold.mjs): `running` holds no sources.
const TEST_RUNNING = 'running';
const TEST_COMPILING = 'compiling';

export const findReal = (tool, env = process.env, shimDir = SHIM_DIR) => findRealTool(tool, env, shimDir);

const quoted = (a) => (/[\s"&|<>^]/.test(a) ? `"${a.replace(/"/g, '\\"')}"` : a);

// A .cmd or .bat wrapper runs through cmd.exe as one command line (an argument list beside `shell: true` is DEP0190, a warning per start).
// A start that fails (spawn throws for a file the system cannot execute, or emits `error`) names the program and ends the run
// with EXIT_NOT_STARTED instead of a bare stack trace.
function start(real, args, env, stdio) {
  const report = (e) => process.stderr.write(`${notBuiltLine(`could not start ${real}: ${e.message}`)}\n`);
  try {
    const child = /\.(cmd|bat)$/i.test(real)
      ? spawn([`"${real}"`, ...args.map(quoted)].join(' '), { stdio, env, shell: true })
      : spawn(real, args, { stdio, env });
    child.on('error', report);
    return child;
  } catch (e) {
    report(e);
    return null;
  }
}

function reprioritise(pid, value) {
  try { setPriority(pid, value); } catch { /* priority is a courtesy */ }
}

// The tool is born lowered: a process takes a lowered priority only from a parent already at it, and the rustup proxy
// starts the real cargo at once (KIT-T2214). Windows lets this process go back to its own level after the start.
function startAt(level, real, args, env, stdio) {
  const own = getPriority();
  reprioritise(0, Math.max(own, level));
  try { return start(real, args, env, stdio); } finally { reprioritise(0, own); }
}

function forwardUntilProgram(child, release) {
  let tail = '';
  child.stderr.on('data', (chunk) => {
    process.stderr.write(chunk);
    tail = (tail + chunk).split('\n').slice(-2).join('\n');
    if (tail.split('\n').some((l) => PROGRAM_STARTED.test(l))) release();
  });
}

const holderLine = (state) => (state.holds.length ? `${describeHolder(state.holds[0], state.budget)}\n` : '');

// The drive-space checks of build-sweep/shim-gate.mjs. A build runs without them rather than not at all when they do not load.
const NO_STORAGE_GATE = { beforeBuild: () => null, whileBuilding: () => ({ poll: () => null }), afterBuild() {} };
const storageGate = () => import('../build-sweep/shim-gate.mjs').catch((e) => {
  process.stderr.write(`[build-storage] the drive-space checks did not load, the build goes on: ${e.message}\n`);
  return NO_STORAGE_GATE;
});

// The merged compile ahead of this build's own command (merge-queued.mjs) -> why the build must not go on, or ''. A fault of
// this extra step is said and the build goes on without it.
async function compileForQueued({ merge, targetDir, slot, targets, launch, full }) {
  try {
    const waiting = liveTicketRecords(queueDir());
    const call = mergedCall(merge, notServed(targetDir, waiting).filter((t) => !parkedOn(t)));
    if (!call) return '';
    markServed(targetDir, call.names, waiting);
    const logFile = join(targetDir, 'broker', 'merged-build.log');
    process.stderr.write(`[build-merge] this build first compiles ${call.targets.tests.length + call.targets.examples.length} test files and examples, its own and those of ${call.names.length} queued build(s) of the same package, into ${logFile}; then it runs as written\n`);
    slot.update({ targets: call.targets });
    let why = 'stopped while it compiled for the queued builds';
    const watch = () => { const reason = full(); if (reason) why = reason; return Boolean(reason); };
    return await runMerged({ call, launch, logFile, watch }) === 'stopped' ? why : '';
  } catch (e) {
    process.stderr.write(`[build-merge] nothing was compiled for the queued builds: ${e.message}\n`);
    return '';
  } finally { slot.update({ targets }); }
}

async function runGated(real, tool, args, verdict, cwd) {
  const asked = requestedJobs(args) ?? (Number(process.env.CARGO_BUILD_JOBS) || cargoConfigJobs(cwd) || availableParallelism());
  const maxWaitMs = (Number(process.env.CLAUDE_KIT_BUILD_MAX_WAIT_S) || DEFAULT_MAX_WAIT_S) * 1000;
  const label = `${cwd}: ${tool} ${shownArgs(args, namedSub(tool, args, cwd))}`.slice(0, LABEL_CHARS);
  const { scope, via, reason, crates, targetDir: metaTarget } = compiledScope(args, cwd, findReal('cargo') || 'cargo');
  const targetDir = targetDirOf(args, process.env, metaTarget, cwd);
  const storage = await storageGate();
  const output = { args, targetDir, cwd };
  const noRoom = await storage.beforeBuild(output);
  if (noRoom) { process.stderr.write(`${notBuiltLine(noRoom)}\n`); return EXIT_REFUSED; }
  // What has to be compiled: the local crates and the dependencies with nothing built yet. Unread metadata stays 0.
  const toCompile = crates && crates + missingDependencies({ args, sub: verdict.sub, targetDir, cwd, cargo: findReal('cargo') || 'cargo' });
  const requested = widthFor({ requested: asked, crates: toCompile, cold: targetIsCold(targetDir), mode: widthMode(), explicit: requestedJobs(args) != null });
  if (requested < asked) process.stderr.write(`[build-budget] ${tool} asked for ${asked} cores; sized to ${requested} for ${toCompile} crates in a warm target folder\n`);
  const deadline = Date.now() + maxWaitMs;
  let told = false;
  // Time parked for another writer's edit is no queue wait: it lengthens the wait by what it lasted.
  const shouldCancel = (parkedMs) => {
    if (!told) {
      told = true;
      markWaiting();
      const state = snapshot();
      process.stderr.write(`[build-budget] queued for ${Math.min(requested, state.budget)} cores (budget ${state.budget}); waits up to ${maxWaitMs / 1000} s for them, then exits not started\n${holderLine(state)}${formatSnapshot(state)}\n`);
    }
    return Date.now() - parkedMs > deadline;
  };
  const writer = process.env[WRITER_ENV] || '';
  const targets = targetSelection(args);
  const merge = tool === 'cargo' ? mergeRequest(args, { cwd, env: process.env, targetDir }) : null;
  const meta = { scope, scopeVia: via, scopeReason: reason, writer, targetDir, crates, kind: kindOf(verdict), ...(targets ? { targets } : {}), ...(merge ? { merge } : {}) };
  const onParked = (w) => {
    process.stderr.write(`[build-budget] holding the start up to ${START_WAIT_S}s: ${w.writer || 'another writer'} has an edit to ${w.file} under way, to land first (one begun from now on does not hold this build); the queue goes on without this build meanwhile\n`);
  };
  const slot = acquireBuildSlot(`${tool} ${verdict.sub}`, { jobs: requested, elastic: true, force: true, label, cwd, shouldCancel, meta, onParked });
  clearWaiting();
  if (slot.cancelled) {
    const state = snapshot();
    process.stderr.write(`${holderLine(state)}${formatSnapshot(state)}\n${queuedGiveUpLine(maxWaitMs / 1000)}\n`);
    noteGiveUp();
    return EXIT_QUEUED;
  }
  alignSources(cwd, targetDir);
  const cores = slot.granted;
  if (requested > cores) process.stderr.write(`[build-budget] ${tool} asked for ${requested} cores, running on ${cores}\n`);
  // A build may grow up to what it asked for; an explicit width, a run and a jobserver of the caller's stay as they are.
  const grows = tool === 'cargo' && requestedJobs(args) == null && !verdict.runs && !process.env.CARGO_MAKEFLAGS && widthMode() === 'scope';
  const pool = grows ? await openJobPool({ cores, ceiling: Math.min(asked, limits().budget) }) : null;
  const env = deeper({ ...process.env, ...heldEnv(process.env, cores), ...pool?.env });
  // A cargo test or cargo run on Windows starts the built binary as a copy, so its file is free for another writer's relink (KIT-T1677, KIT-T1709).
  const clamped = clampJobs(args, cores);
  const runArgs = tool === 'cargo' && COPY_RUNNER_SUBS.has(verdict.sub) ? withCopyRunner(clamped, { cwd, env }) : clamped;
  const level = limits().game ? constants.priority.PRIORITY_LOW : constants.priority.PRIORITY_BELOW_NORMAL;
  // On Windows the copy runner puts the program of a `cargo run` back at this priority. A run without it (the project has
  // its own runner) could not be put back, so only the started process is lowered, once it is running.
  const restores = verdict.runs && runArgs !== clamped;
  const lateOnly = verdict.runs && !restores && process.platform === 'win32';
  const space = storage.whileBuilding(output);
  if (merge && mergeMode() === 'on' && widthMode() !== 'full') {
    const launch = (mergedArgs, to) => startAt(level, real, mergedArgs, { ...env, CARGO_TARGET_DIR: targetDir }, to);
    const stopped = await compileForQueued({ merge, targetDir, slot, targets, launch, full: () => space.poll() });
    if (stopped) {
      pool?.close();
      slot.release();
      process.stderr.write(`${notBuiltLine(stopped)}\n`);
      return EXIT_NOT_STARTED;
    }
  }
  if (restores) env[PROGRAM_PRIORITY_ENV] = String(getPriority());
  const stdio = ['inherit', 'inherit', verdict.runs || verdict.tests ? 'pipe' : 'inherit'];
  const child = lateOnly ? start(real, runArgs, env, stdio) : startAt(level, real, runArgs, env, stdio);
  if (!child) { pool?.close(); slot.release(); return EXIT_NOT_STARTED; }
  if (lateOnly) reprioritise(child.pid, level);
  let building = true;
  if (verdict.runs) forwardUntilProgram(child, () => { building = false; slot.release(); });
  else if (verdict.tests) {
    watchTestOutput(child.stderr, {
      write: (chunk) => process.stderr.write(chunk),
      onRunning: () => slot.update({ phase: TEST_RUNNING, rustc: 0 }),
      onCompiling: () => slot.update({ phase: TEST_COMPILING }),
    });
  }
  for (const sig of ['SIGINT', 'SIGTERM']) process.on(sig, () => child.kill(sig));
  // A hold grows in the turn to take cores, which lasts until its record says so.
  const turn = grantTurn();
  const resize = (width) => {
    process.stderr.write(`[build-budget] now running on ${width} cores${width === cores ? ': another build waits for cores' : ''}\n`);
    pool.resize(width);
  };
  const phase = phaseWatch({ slot, pid: child.pid, tests: verdict.tests, room: () => (turn.take(0) ? freeCores() : 0), stretch: pool && { ceiling: Math.min(asked, limits().budget), waiting: buildsWait, resize } });
  const watching = setInterval(() => {
    phase.poll();
    turn.release();
    const full = building && space.poll();
    if (full) { process.stderr.write(`${notBuiltLine(full)}\n`); building = false; killTree(child.pid); }
  }, PHASE_POLL_MS);
  return new Promise((done) => {
    child.on('exit', (code, signal) => { clearInterval(watching); pool?.close(); slot.release(); storage.afterBuild(output); done(code ?? (signal ? 1 : 0)); });
    child.on('error', () => { clearInterval(watching); pool?.close(); slot.release(); done(EXIT_NOT_STARTED); });
  });
}

// The runner the budget file names for the project `cwd` lies in: `"runner": "rust"` for all, or `{ "D:/dev/game": "rust" }` by
// folder, the deepest first; `node` when it names none. CLAUDE_KIT_BUILD_RUNNER overrides, and is how kit-build hands a call back.
function runnerFor(cwd) {
  if (process.env.CLAUDE_KIT_BUILD_RUNNER) return process.env.CLAUDE_KIT_BUILD_RUNNER;
  let named;
  try { named = JSON.parse(readFileSync(budgetConfigPath(), 'utf8')).runner; } catch { return 'node'; }
  if (typeof named !== 'object' || !named) return named;
  const folder = (path) => `${path.replace(/\\/g, '/').replace(/\/+$/, '').toLowerCase()}/`;
  const holding = Object.keys(named).filter((path) => folder(cwd).startsWith(folder(path)));
  return named[holding.sort((a, b) => folder(b).length - folder(a).length)[0]];
}

function logMissingProgram(cwd) {
  try {
    const dir = join(stateDir(), 'build-log');
    const ts = new Date().toISOString();
    mkdirSync(dir, { recursive: true });
    appendFileSync(join(dir, `${ts.slice(0, 10)}.jsonl`), `${JSON.stringify({ kind: 'build', event: 'fell-back', id: `${Date.now()}-${process.pid}`, ts, runner: 'node', project: basename(cwd), why: `${RUST_RUNNER} is not there` })}\n`);
  } catch (e) { process.stderr.write(`[build-log] not written, the build goes on: ${e.message}\n`); }
}

function runRust(args) {
  const child = start(RUST_RUNNER, ['--kit', KIT_ROOT, '--node', process.execPath, 'cargo', ...args], process.env, 'inherit');
  if (!child) return EXIT_NOT_STARTED;
  // An interrupt reaches that program too, which ends once cargo has.
  for (const sig of ['SIGINT', 'SIGTERM']) process.on(sig, () => {});
  return new Promise((done) => {
    child.on('exit', (code) => done(code ?? 1));
    child.on('error', () => done(EXIT_NOT_STARTED));
  });
}

async function main([tool, ...args]) {
  if (tool === 'cargo' && runnerFor(process.cwd()) === 'rust') {
    if (existsSync(RUST_RUNNER)) return runRust(args);
    logMissingProgram(process.cwd());
  }
  if (shimDepth(process.env) >= MAX_DEPTH) {
    process.stderr.write(`${notBuiltLine(`${tool}: the build shim has started itself ${MAX_DEPTH} times in a row; stopped. A shim folder is ahead of the real ${tool} on PATH and no real one was found past it (KIT-T1830)`)}\n`);
    return EXIT_NOT_STARTED;
  }
  const real = findReal(tool);
  if (!real) { process.stderr.write(`${notBuiltLine(`${tool}: not found on PATH`)}\n`); return EXIT_NOT_FOUND; }
  const cwd = process.cwd();
  const judged = classify(tool, args, cwd);
  if (judged.sub === 'clean') {
    // Loaded for a clean alone, so no other cargo call pays for it or fails with it.
    const { cleanRefusal } = await import('./clean-guard.mjs');
    const unclean = cleanRefusal({ args, cwd, cargo: real });
    if (unclean) { process.stderr.write(`${unclean}\n`); return EXIT_REFUSED; }
  }
  const verdict = process.env[HELD_ENV] ? { gated: false } : judged;
  if (verdict.gated) {
    const targetDir = targetDirOf(args, process.env, '', cwd);
    // The tree whose sources are built: the named manifest's, else the folder the command runs in.
    const where = workspaceArgs(args, cwd);
    const foreign = foreignTarget(targetDir, where.manifest ? dirname(where.manifest) : where.cwd);
    if (foreign) { process.stderr.write(`${foreignTargetText({ targetDir, ...foreign })}\n${notBuiltLine('the target folder was refused (above)')}\n`); return EXIT_REFUSED; }
    for (const line of shimConfigWarnings(args, cwd)) process.stderr.write(`${line}\n`);
    return runGated(real, tool, args, verdict, cwd);
  }
  const child = start(real, args, deeper(process.env), 'inherit');
  if (!child) return EXIT_NOT_STARTED;
  return new Promise((done) => {
    child.on('exit', (code, signal) => done(code ?? (signal ? 1 : 0)));
    child.on('error', () => done(EXIT_NOT_STARTED));
  });
}

if (isMain(import.meta.url)) {
  process.exitCode = await main(process.argv.slice(2));
}
