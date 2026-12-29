// guard.mjs — is a build folder in use right now, and by what (KIT-T636, KIT-T2267).
//
//   processSnapshot(run?, platform?) -> [{ pid, name, exe, cmd }] | null   null when the list failed, came back empty or timed out
//   budgetHolds(dir?)                -> the live build-budget holds and the queued builds, or null when one cannot be read
//   inUse(folder, { processes, holds }) -> string | null
//     folder = { dir, repo, paths: [every path the build folder and its profiles are known by, real ones included] }
//   programsIn(folder, processes)    -> [exe path]   programs running out of the folder
//
// Only the folder in use is named: by the target folder of a budget hold, a compiler's --out-dir, or a path on a cargo command line.
// A hold that records no target folder covers every build folder of the project it was started in. A cargo nothing here can place
// spares no folder by itself: clearing takes cargo's own lock on each folder first (profile-lock.mjs). Without the process list or
// the holds nothing can be ruled out, so every folder counts as in use.

import { execFileSync } from 'node:child_process';
import { existsSync, readFileSync, readdirSync } from 'node:fs';
import { hostname } from 'node:os';
import { join } from 'node:path';
import { SLOT_PREFIX, alive, queueDir, readRec, slotDir } from '../broker/build-slot-store.mjs';
import { pidAlive } from '../broker/lock.mjs';

const CARGO = /^(cargo|cargo-nextest)(\.exe)?$/i;
const COMPILER = /^(cargo|cargo-nextest|rustc|rustdoc|clippy-driver)(\.exe)?$/i;
const SCAN_TIMEOUT_MS = 20000;
const SCAN_BUFFER_BYTES = 1 << 26;
const FIELD = '\t';
const TORN_WRITE = 'tmp-';
const WINDOWS_LIST = [
  '-NoProfile', '-NonInteractive', '-Command',
  '$ErrorActionPreference = "Stop"; foreach ($p in Get-CimInstance Win32_Process) { "$($p.ProcessId)`t$($p.Name)`t$($p.ExecutablePath)`t$($p.CommandLine)" }',
];
const POSIX_NAMES = ['-axo', 'pid=,comm='];
const POSIX_ARGS = ['-axo', 'pid=,args='];

export const comparable = (p) => String(p).replace(/\\/g, '/').replace(/\/+$/, '').toLowerCase();
export const within = (path, dir) => comparable(path) === comparable(dir) || comparable(path).startsWith(`${comparable(dir)}/`);

const runTool = (cmd, args) => execFileSync(cmd, args, {
  encoding: 'utf8', timeout: SCAN_TIMEOUT_MS, maxBuffer: SCAN_BUFFER_BYTES, windowsHide: true, stdio: ['ignore', 'pipe', 'ignore'],
});

function windowsProcesses(run) {
  return run('powershell', WINDOWS_LIST).split(/\r?\n/).filter(Boolean).map((line) => {
    const [pid, name = '', exe = '', ...cmd] = line.split(FIELD);
    return { pid: Number(pid), name, exe, cmd: cmd.join(FIELD) };
  });
}

// `comm` may hold spaces (a macOS app path), so names and arguments are two listings matched by pid.
function posixProcesses(run) {
  const rows = (args) => run('ps', args).split('\n').map((l) => /^\s*(\d+)\s+(.*)$/.exec(l)).filter(Boolean);
  const commands = new Map(rows(POSIX_ARGS).map(([, pid, cmd]) => [pid, cmd]));
  return rows(POSIX_NAMES).map(([, pid, comm]) => ({ pid: Number(pid), name: comm.trim().split('/').pop(), exe: comm.trim(), cmd: commands.get(pid) || '' }));
}

export function processSnapshot(run = runTool, platform = process.platform) {
  try {
    const list = platform === 'win32' ? windowsProcesses(run) : posixProcesses(run);
    return list.length ? list : null;
  } catch {
    return null;
  }
}

// Read without liveHolds(), which deletes dead records: a sweep only reads.
export function budgetHolds(dir = slotDir()) {
  try {
    if (!existsSync(dir)) return [];
    const holds = [];
    const queue = queueDir(dir);
    const waiting = existsSync(queue) ? readdirSync(queue).filter((n) => !n.startsWith(TORN_WRITE)).map((n) => join(queue, n)) : [];
    const running = readdirSync(dir).filter((n) => n.startsWith(SLOT_PREFIX)).map((n) => join(dir, n));
    for (const path of [...running, ...waiting]) {
      const record = readRec(path);
      if (!record && existsSync(path)) return null;
      if (alive(record)) holds.push(record);
    }
    return holds;
  } catch {
    return null;
  }
}

function brokerLocked(dir) {
  const lock = join(dir, 'broker', 'broker.lock');
  if (!existsSync(lock)) return false;
  try {
    const held = JSON.parse(readFileSync(lock, 'utf8'));
    return held.host !== hostname() || pidAlive(held.pid);
  } catch {
    return true;
  }
}

const spaced = (text) => `/${comparable(text).replace(/["'\s=]/g, '/')}/`;
const names = (process, dir) => spaced(process.cmd).includes(spaced(dir));

export function inUse(folder, { processes, holds }) {
  if (!processes) return 'the process list could not be read';
  if (!holds) return 'the build budget could not be read';
  const mine = (path) => folder.paths.some((dir) => within(path, dir));
  const hold = holds.find((h) => (h.targetDir ? mine(h.targetDir) : h.cwd && within(h.cwd, folder.repo)));
  if (hold) return `a build is using it (pid ${hold.pid})`;
  const build = processes.find((p) => (COMPILER.test(p.name) && folder.paths.some((dir) => names(p, dir))) || (CARGO.test(p.name) && names(p, folder.repo)));
  if (build) return `${build.name.replace(/\.exe$/i, '')} is running against it (pid ${build.pid})`;
  return brokerLocked(folder.dir) ? 'a build broker holds it' : null;
}

export function programsIn(folder, processes) {
  return (processes || []).map((p) => p.exe).filter((exe) => exe && folder.paths.some((dir) => within(exe, dir)));
}
