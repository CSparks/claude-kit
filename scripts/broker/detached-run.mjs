// detached-run.mjs — `builds --run` and `builds --result` (KIT-T1283): run a long command ONCE, in a process that outlives the
// agent's turn, and learn its end without sleeping or polling. A subagent's background children die with it and the no-wait gate
// (hooks/broker-wait-gate.mjs, KIT-D115) refuses sleeps and polls, yet a probe capture or census takes 2 to 6 minutes, longer than
// one foreground call. The launcher starts a detached worker (its own parent exits at once, so the harness's process-tree kill of
// the agent's shells finds nothing), may wait ONCE in the same call (the window of `builds --wait`), and otherwise returns the id:
// the end is one line in <target>/broker/finished.log (the orchestrator's Monitor, finished-log.mjs) and `builds --result <id>`
// reads the record once.
//
//   builds --run "<command>" [--out <file>] [--limit <s> --why "<reason>"] [--timeout <s> --tool-timeout <s>]
//       the run is stopped after RUN_LIMIT_S.DEFAULT s of running; the time its builds wait in the build queue is counted apart,
//       only while every live build of the run waits (run-waiting.mjs, KIT-T2110)
//       (run-limit-clock.mjs) and a build of the run waits there up to that same limit (KIT-T1804); a queued run says so in
//       `builds --result` (run-queue-wait.mjs, KIT-T2065); a run known to be longer raises it up to RUN_LIMIT_S.MAX with a reason,
//       which the record, describeRun and its finished.log line carry (KIT-T1377)
//       the command runs in the directory the call starts in (the project root); the source-shell gate accepts only this
//       surface: --out under target/ or the scratchpad, numbers for the three time flags, no other flag (a --cwd is refused:
//       put a `cd <dir> &&` inside the quoted command instead)
//       exit = the command's exit when it ended inside the wait window; 2 when it still runs (id, out file and how to resume named)
//   builds --result <id>      one read of the record: running, or ended with its exit and the tail of the output
//
//   startRun({ command, cwd, out, writer, limitS, windowS, root }) -> record     the record written, the worker spawned detached;
//       windowS, the seconds the caller waits, reaches the command as the window end (run-window.mjs, KIT-T2012)
//   readRun(root, id)                                      -> record | null
//   locateRun(cwd, id)                                     -> { record, roots }  the record under the caller's checkout, else under a superproject or submodule of it
//   missingRunText(id, roots)                              -> the answer for an unknown id: names every folder looked in and where to call from
//   waitRun(root, id, { capS, pollMs, now, sleep })        -> record     the record once ended, or when capS passes
//   describeRun(record, tailLines?)                        -> text for the caller
//   runCli(argv)                                           -> exit code, printing the outcome
// The command runs with CARGO_LOG asking for cargo's fingerprint lines (fingerprint-log.mjs); at the end they leave the output file and the
// record carries `dirty`, which `builds --result` summarises as the crates cargo rebuilt and why. `builds --run` warns on stderr when a cargo
// --manifest-path reaches into a workspace whose .cargo the working directory will not load (manifest-config.mjs).
// The record is replaced whole, never torn, and while a build of the run waits for cores the worker records the wait so far
// (`waitedS`), so `builds --result` shows the running time apart from it (KIT-T2092, KIT-T2090).
// The worker is this file run with `--worker <record path>`; the command runs through Git for Windows' bash -c (git-bash.mjs; never a bare `bash`, which may be WSL) with
// bin/build-shims first on PATH, so a cargo call inside it takes cores from the machine budget like any other.
// A command that ends on a stale-incremental link failure runs once more after its crate's incremental units are cleared, within the
// same time limit and only once no other build holds the target folder (detached-recover.mjs, KIT-T500); the output and the record say so.
// A command that names `git ... push` runs the repo's pre-push hook before the push (push-gate.mjs, KIT-T1766), so a long gate
// never holds the remote connection open inside `git push`.

import { execFileSync, spawn, spawnSync } from 'node:child_process';
import { appendFileSync, closeSync, existsSync, mkdirSync, openSync, readFileSync, renameSync, rmSync, writeFileSync, writeSync } from 'node:fs';
import { delimiter, dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { WRITER_ENV } from '../../hooks/lib/build-wrap.mjs';
import { LAUNCHER_EXAMPLE, LAUNCHER_NOTES, LAUNCHER_USAGE, RUN_LIMIT_S } from '../../hooks/lib/builds-run-usage.mjs';
import { limitProblem } from '../../hooks/lib/builds-run-args.mjs';
import { parseFlags } from './cli.mjs';
import { releasedLine, releaseKilledGitLocks } from './killed-git-locks.mjs';
import { recordFinished } from './finished-log.mjs';
import { FINGERPRINT_ENV, harvestDirty } from './fingerprint-log.mjs';
import { commandConfigWarnings } from './manifest-config.mjs';
import { recoverStaleLink } from './detached-recover.mjs';
import { GIT_BASH_MISSING, resolveGitBash } from './git-bash.mjs';
import { withPushGate } from './push-gate.mjs';
import { waitWindow } from './wait-limits.mjs';
import { EXIT_QUEUED, NEVER_STARTED_TEXT, QUEUED_ENV, QUEUED_STATUS, WAITING_ENV, neverStarted } from './queue-timeout.mjs';
import { limitClock } from './run-limit-clock.mjs';
import { queuedText } from './run-queue-wait.mjs';
import { BUILD_STATE, readWaiting, recordBuild } from './run-waiting.mjs';
import { buildFolders, queueFor } from './build-folder-queue.mjs';
import { windowEnv } from './run-window.mjs';
import { namedWriter } from './writer-notes.mjs';
import { cancelNote, isCancelled, runCancel } from './detached-cancel.mjs';

const SELF = fileURLToPath(import.meta.url);
const SHIM_DIR = resolve(dirname(SELF), '..', '..', 'bin', 'build-shims');
const MAX_WAIT_ENV = 'CLAUDE_KIT_BUILD_MAX_WAIT_S';
const LIMIT_TICK_MS = 250;
const DEFAULT_LIMIT_S = RUN_LIMIT_S.DEFAULT;
const POLL_MS = 500;
const MS_PER_SECOND = 1000;
const TAIL_LINES = 30;
const REBUILT_SHOWN = 6;
const EXIT = { ENDED_OK: 0, RUNNING: 2, USAGE: 64, CANCELLED: 130 };
export const RUN_STATUS = { RUNNING: 'running', ENDED: 'ended', TIMEOUT: 'timeout', QUEUED_TIMEOUT: QUEUED_STATUS, CANCELLED: 'cancelled' };
const STATUS = RUN_STATUS;
const sleepMs = (ms) => Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, ms);

export const runsDir = (root) => join(root, 'target', 'broker', 'runs');
const recordPath = (root, id) => join(runsDir(root), `${id}.json`);
const WAITING_SUFFIX = '.waiting';
// The folder where a run's builds say whether they wait for cores (run-waiting.mjs).
export const waitingDirOf = (record) => `${recordPath(record.root, record.id)}${WAITING_SUFFIX}`;

// The record is replaced whole: a reader polling while the worker writes sees the old record or the new one, never a torn file (KIT-T2092).
export function writeRecord(path, record) {
  const staging = `${path}.${process.pid}.tmp`;
  try {
    writeFileSync(staging, JSON.stringify(record));
    renameSync(staging, path);
  } catch {
    writeFileSync(path, JSON.stringify(record));
  } finally {
    rmSync(staging, { force: true });
  }
}

function repoRoot(cwd) {
  try { return execFileSync('git', ['rev-parse', '--show-toplevel'], { cwd, encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'], windowsHide: true }).trim(); } catch { return cwd; }
}

export const readRun = (root, id) => { try { return JSON.parse(readFileSync(recordPath(root, id), 'utf8')); } catch { return null; } };

const git = (cwd, args) => { try { return execFileSync('git', args, { cwd, encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'], windowsHide: true }).trim(); } catch { return ''; } };

// The checkouts a run started from `cwd`'s tree may have recorded in: its own root, the superprojects above it and the
// submodules of each (a run started in rapid-game/rust keeps its record under rapid-game, looked up from the demo root).
export function runRoots(cwd) {
  const own = repoRoot(cwd);
  const roots = [own];
  for (let up = git(own, ['rev-parse', '--show-superproject-working-tree']); up && !roots.includes(up); up = git(up, ['rev-parse', '--show-superproject-working-tree'])) roots.push(up);
  for (const root of [...roots]) {
    const paths = git(root, ['config', '-f', '.gitmodules', '--get-regexp', '^submodule\\..*\\.path$']).split('\n').map((l) => l.trim().split(/\s+/)[1]).filter(Boolean);
    for (const sub of paths) if (existsSync(join(root, sub)) && !roots.includes(resolve(root, sub))) roots.push(resolve(root, sub));
  }
  return roots;
}

/** The record of run `id` and the roots searched: the caller's checkout first, then its superprojects and their submodules. */
export function locateRun(cwd, id) {
  const roots = runRoots(cwd);
  const root = roots.find((r) => readRun(r, id));
  return { record: root ? readRun(root, id) : null, roots };
}

export const missingRunText = (id, roots) => [`builds --result: no such run record ${id}, looked in:`, ...roots.map((r) => `  ${runsDir(r)}`), 'A run is recorded under the checkout it started in: call builds --result from that folder (or one inside the same checkout).'].join('\n');

export function startRun({ command, cwd = process.cwd(), out = '', writer = '', limitS = DEFAULT_LIMIT_S, why = '', windowS = 0, root = repoRoot(cwd) }) {
  mkdirSync(runsDir(root), { recursive: true });
  const id = `run-${new Date().toISOString().replace(/\D/g, '').slice(0, 14)}-${Math.random().toString(36).slice(2, 6)}`;
  const logFile = out ? resolve(cwd, out) : join(runsDir(root), `${id}.log`);
  mkdirSync(dirname(logFile), { recursive: true });
  const reason = String(why || '').replace(/\s+/g, ' ').trim();
  const record = { id, command, cwd: resolve(cwd), root, out: logFile, writer, limitS, ...(reason ? { why: reason } : {}), ...(windowS ? { windowS } : {}), status: STATUS.RUNNING, startedAt: new Date().toISOString() };
  writeRecord(recordPath(root, id), record);
  const worker = spawn(process.execPath, [SELF, '--worker', recordPath(root, id)], { detached: true, stdio: 'ignore', windowsHide: true, env: process.env });
  worker.unref();
  return record;
}

export function waitRun(root, id, { capS, pollMs = POLL_MS, now = Date.now, sleep = sleepMs } = {}) {
  const begun = now();
  for (;;) {
    const record = readRun(root, id);
    const unreadable = !record && existsSync(recordPath(root, id));
    if ((!record && !unreadable) || (record && record.status !== STATUS.RUNNING) || now() - begun >= capS * MS_PER_SECOND) return record;
    sleep(pollMs);
  }
}

const tailOf = (file, lines) => { try { return readFileSync(file, 'utf8').split(/\r?\n/).filter((l, i, all) => l || i < all.length - 1).slice(-lines).join('\n'); } catch { return ''; } };
const seconds = (a, b) => Math.max(0, Math.round((Date.parse(b) - Date.parse(a)) / MS_PER_SECOND));

const limitText = (record) => `limit ${record.limitS} s${record.why ? `, raised: ${record.why}` : ''}${record.waitedS ? `, queued ${record.waitedS} s, not counted in the limit` : ''}`;

export function describeRun(record, tailLines = TAIL_LINES) {
  if (!record) return 'builds --result: no such run record';
  const head = `run ${record.id}: ${record.command}`;
  if (record.status === STATUS.RUNNING) {
    const queuedSince = readWaiting(waitingDirOf(record)).since;
    const sinceStart = seconds(record.startedAt, new Date().toISOString());
    return [head, `  still running since ${record.startedAt.slice(11, 19)}Z (${sinceStart} s, ran ${Math.max(0, sinceStart - (record.waitedS || 0))} s, ${limitText(record)})`,
      ...(record.waitingFor ? [`  waiting for ${record.waitingFor} (not counted in the limit)`] : queuedSince ? [queuedText(record, Date.now() - queuedSince)] : []), `  output: ${record.out}`,
      `  DO NOT ASK FOR ITS RESULT: there is none until it ends, and \`builds --result\` or \`--wait\` on it now is refused. Its end is one line in ${join(record.root, 'target', 'broker', 'finished.log')} (${record.id} exit<N>|timeout|queued-timeout).`,
      '  Do not sleep or poll: finish what needs no result, then write your handoff naming this id and the output file, and end; the orchestrator resumes you from that line,',
      `  and only then \`builds --result ${record.id}\` reads it.`].join('\n');
  }
  const verdicts = { [STATUS.CANCELLED]: `cancelled by ${record.cancelledBy}`, [STATUS.TIMEOUT]: `stopped at its ${record.limitS} s limit`,[STATUS.QUEUED_TIMEOUT]: `${NEVER_STARTED_TEXT} (exit ${record.exit})` };
  const verdict = verdicts[record.status] || `ended with exit ${record.exit}`;
  return [head, `  ${verdict} after ${seconds(record.startedAt, record.endedAt)} s (${limitText(record)})`, `  output: ${record.out}`, ...(record.recovered ? [`  broker: ${record.recovered}`] : []), ...rebuiltLine(record.dirty), tailOf(record.out, tailLines)].join('\n');
}

function rebuiltLine(dirty) {
  if (!dirty?.length) return [];
  const crates = [...new Set(dirty.map((d) => d.crate))];
  const shown = dirty.slice(0, REBUILT_SHOWN).map((d) => `${d.crate} (${d.reason})`).join(', ');
  return [`  cargo rebuilt ${crates.length} crate${crates.length === 1 ? '' : 's'}: ${shown}${dirty.length > REBUILT_SHOWN ? `, +${dirty.length - REBUILT_SHOWN} more` : ''}`];
}

// pipefail makes a pipeline's exit the failing stage's, so `cargo build 2>&1 | tail` records cargo's status (KIT-T1771).
const bashScript = (command) => `(set -o pipefail) 2>/dev/null && set -o pipefail\n${withPushGate(command)}`;

export function shellFor(command) {
  if (process.platform !== 'win32') return ['sh', ['-c', bashScript(command)]];
  const bash = resolveGitBash();
  return bash ? [bash, ['-c', bashScript(command)]] : ['cmd.exe', ['/d', '/s', '/c', command]];
}

// True when the shell the run uses accepts `set -o pipefail`, so a pipeline's exit is its first failing stage's (the cmd.exe fallback has none).
export function appliesPipefail([file, args]) {
  if (args[0] !== '-c') return false;
  try { return spawnSync(file, ['-c', '(set -o pipefail) 2>/dev/null'], { stdio: 'ignore', windowsHide: true }).status === 0; } catch { return false; }
}

function killTree(pid) {
  try {
    if (process.platform === 'win32') execFileSync('taskkill', ['/PID', String(pid), '/T', '/F'], { stdio: 'ignore', windowsHide: true });
    else process.kill(pid, 'SIGKILL');
  } catch { /* already gone */ }
}

// Holds the build folders the command writes (build-folder-queue.mjs), telling `onWait` each new thing it waits for.
async function takeFolders(record, { onWait, isStopped }) {
  const wanted = buildFolders(record.command, record.cwd);
  if (!wanted.length) return null;
  const queue = queueFor(wanted, { run: record.id, command: record.command });
  let told = '';
  for (let blocked = queue.take(); blocked && !isStopped(); blocked = queue.take()) {
    const text = `build folder ${blocked.dir}, held by run ${blocked.holder.run || '(starting)'}: ${blocked.holder.command || ''}`;
    if (text !== told) onWait(told = text);
    await new Promise((done) => setTimeout(done, POLL_MS));
  }
  return queue;
}

// The worker: one command, its output to the record's file, its end written to the record and to finished.log.
// A stale-incremental link failure (KIT-T500) is recovered once: the failing crate's units are cleared and the command runs again
// inside the same time limit; the note goes to the output and the record (`recovered`).
async function work(path) {
  const record = JSON.parse(readFileSync(path, 'utf8'));
  let fd = openSync(record.out, 'w');
  const [file, args] = shellFor(record.command);
  const pipefail = appliesPipefail([file, args]);
  const queuedMarker = `${path}.queued`;
  const waitingMarker = `${path}${WAITING_SUFFIX}`;
  const env = {
    ...FINGERPRINT_ENV, ...process.env, PATH: `${SHIM_DIR}${delimiter}${process.env.PATH || ''}`, ...(record.writer ? { [WRITER_ENV]: record.writer } : {}),
    [QUEUED_ENV]: queuedMarker, [WAITING_ENV]: waitingMarker, [MAX_WAIT_ENV]: String(record.limitS), ...windowEnv(record.startedAt, record.windowS),
  };
  const launch = () => spawn(file, args, { cwd: record.cwd, stdio: ['ignore', fd, fd], env, windowsHide: true });
  let child = null;
  let folders = null;
  let timedOut = false;
  let cancelledBy = '';
  const isStopped = () => timedOut || !!cancelledBy;
  let recovered = '';
  const clock = limitClock({ limitMs: record.limitS * MS_PER_SECOND, waiting: () => readWaiting(waitingMarker).waiting });
  let shownWaitedS = 0;
  const stopCommand = () => {
    if (!child) return;
    killTree(child.pid);
    appendFileSync(record.out, releasedLine(releaseKilledGitLocks({ cwd: record.cwd, sinceMs: Date.parse(record.startedAt) })));
  };
  const timer = setInterval(() => {
    if (!isStopped() && (cancelledBy = isCancelled(path))) stopCommand();
    if (clock.tick() && !isStopped()) {
      timedOut = true;
      stopCommand();
    }
    if (!isStopped() && clock.waitedS() !== shownWaitedS) {
      shownWaitedS = clock.waitedS();
      writeRecord(path, { ...record, waitedS: shownWaitedS });
    }
  }, LIMIT_TICK_MS);
  const end = (commandExit) => {
    clearInterval(timer);
    closeSync(fd);
    folders?.release();
    rmSync(waitingMarker, { recursive: true, force: true });
    const queued = !isStopped() && neverStarted(record.out, queuedMarker);
    const exit = cancelledBy ? EXIT.CANCELLED : queued ? EXIT_QUEUED : commandExit;
    const status = cancelledBy ? STATUS.CANCELLED : timedOut ? STATUS.TIMEOUT : queued ? STATUS.QUEUED_TIMEOUT : STATUS.ENDED;
    const waitedS = clock.waitedS();
    rmSync(cancelNote(path), { force: true });
    const ended = harvestDirty({ ...record, status, exit, endedAt: new Date().toISOString(), pid: child?.pid, ...(cancelledBy ? { cancelledBy } : {}),...(pipefail ? { pipefail } : {}), ...(waitedS ? { waitedS } : {}), ...(recovered ? { recovered } : {}) }, record.out, () => undefined);
    writeRecord(path, ended);
    const agent = String(record.writer || '').split('|')[1] || '-';
    recordFinished({ targetDir: join(record.root, 'target') }, { id: record.id, status: status === STATUS.ENDED ? `exit${exit}` : status, agent, ...(record.why ? { limitS: record.limitS, why: record.why } : {}) });
  };
  const retry = () => {
    closeSync(fd);
    fd = openSync(record.out, 'a');
    child = launch();
    child.on('error', () => end(EXIT.USAGE));
    child.on('exit', (code) => { appendFileSync(record.out, `[broker] retry exit ${code ?? EXIT.USAGE}\n`); end(code ?? EXIT.USAGE); });
  };
  const settle = async (code) => {
    if (code && !isStopped()) {
      const found = await recoverStaleLink({ log: readFileSync(record.out, 'utf8'), cwd: record.cwd, root: record.root, env, isAborted: isStopped });
      if (found) {
        recovered = found.note;
        appendFileSync(record.out, `\n[broker] ${found.note}\n`);
        if (found.retry && !isStopped()) return retry();
      }
    }
    return end(code);
  };
  folders = await takeFolders(record, {
    isStopped,
    onWait:(waitingFor) => {
      recordBuild(waitingMarker, BUILD_STATE.WAITING);
      record.waitingFor = waitingFor;
      writeSync(fd, `[builds] waiting for ${waitingFor}\n`);
      writeRecord(path, record);
    },
  });
  if (isStopped()) return end(EXIT.USAGE);
  if (record.waitingFor) {
    rmSync(join(waitingMarker, String(process.pid)), { force: true });
    delete record.waitingFor;
    writeSync(fd, `[builds] build folder free after ${clock.waitedS()} s, starting\n`);
    writeRecord(path, { ...record, waitedS: clock.waitedS() });
  }
  child = launch();
  child.on('error', () => end(EXIT.USAGE));
  child.on('exit', (code) => settle(code ?? EXIT.USAGE));
}

export async function runCli(argv) {
  const flags = parseFlags(argv);
  const subagent = true;
  if (typeof flags.result === 'string') {
    const { record, roots } = locateRun(process.cwd(), flags.result);
    console.log(record ? describeRun(record) : missingRunText(flags.result, roots));
    return record ? (record.status === STATUS.RUNNING ? EXIT.RUNNING : record.exit ?? EXIT.ENDED_OK) : EXIT.USAGE;
  }
  if (flags.cancel !== undefined) {
    const id = typeof flags.cancel === 'string' ? flags.cancel : '';
    const { writer, refused } = namedWriter({ flag: '--cancel', value: id });
    if (refused) {
      console.error(refused);
      return EXIT.USAGE;
    }
    return runCancel({ cwd: process.cwd(), id, writer });
  }
  if (typeof flags.run !== 'string') {
    console.error(`builds --run: a command is required.\n  form:    ${LAUNCHER_USAGE} [--limit <s>]\n  example: ${LAUNCHER_EXAMPLE}\n  ${LAUNCHER_NOTES.join('\n  ')}`);
    return EXIT.USAGE;
  }
  if (process.platform === 'win32' && !resolveGitBash()) {
    console.error(GIT_BASH_MISSING);
    return EXIT.USAGE;
  }
  const why = typeof flags.why === 'string' ? flags.why : '';
  const refused = limitProblem(flags.limit === undefined ? undefined : String(flags.limit), why);
  if (refused) {
    console.error(`builds --run: ${refused}.\n  form: ${LAUNCHER_USAGE} [--limit <s> --why "<reason>"]`);
    return EXIT.USAGE;
  }
  const { writer, refused: unnamed } = namedWriter({ flag: '--run', value: flags.run });
  if (unnamed) {
    console.error(unnamed);
    return EXIT.USAGE;
  }
  for (const line of commandConfigWarnings(flags.run, process.cwd())) console.error(line);
  const windowS = waitWindow(flags, { subagent }).seconds;
  const record = startRun({ command: flags.run, cwd: process.cwd(), out: typeof flags.out === 'string' ? flags.out : '', writer, limitS: Number(flags.limit) || DEFAULT_LIMIT_S, why, windowS });
  const outcome = launchOutcome(waitRun(record.root, record.id, { capS: windowS }), record);
  console.log(outcome.text);
  return outcome.exit;
}

/** What `builds --run` prints and exits with after its one wait: the run's description, or a plain note when its record cannot be read. */
export function launchOutcome(waited, started) {
  if (!waited) {
    const text = `builds --run: the record of run ${started.id} could not be read after the launch (${recordPath(started.root, started.id)}); the run may be going: read it once with \`builds --result ${started.id}\`.`;
    return { text, exit: EXIT.RUNNING };
  }
  return { text: describeRun(waited), exit: waited.status === STATUS.RUNNING ? EXIT.RUNNING : waited.exit ?? EXIT.ENDED_OK };
}

if (process.argv[2] === '--worker' && existsSync(process.argv[3] || '')) await work(process.argv[3]);
