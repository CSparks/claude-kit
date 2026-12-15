// git-locks.mjs — lock files a dead git left in a repo's .git (KIT-T1977). Read-only: it names them and removes nothing.
// A lock is stale when it is older than MIN_AGE_MS and no live git process started early enough to have made it.
//
//   staleLockLines(root, { now, processes }) -> banner lines, [] when nothing is stale
//   `processes()` -> [{ startedMs, cmd }] of live git processes, or null when they cannot be listed

import { spawnSync } from 'node:child_process';
import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs';
import { basename, join, resolve } from 'node:path';

const SECOND_MS = 1000;
const MINUTE_MS = 60 * SECOND_MS;
const HOUR_MS = 60 * MINUTE_MS;
const DAY_MS = 24 * HOUR_MS;
const MIN_AGE_MS = 10 * MINUTE_MS;
// Process start times and file times come from different clocks and roundings.
const CLOCK_SLACK_MS = 5 * SECOND_MS;
const LIST_TIMEOUT_MS = 5 * SECOND_MS;
const MODULE_DEPTH = 4;
const SHOWN = 6;
const LOCK = /\.lock$/;
const HOLDS_NO_LOCK = /fsmonitor--daemon/;

function gitDir(root) {
  const dot = join(root, '.git');
  try {
    if (statSync(dot).isDirectory()) return dot;
    const link = /^gitdir:\s*(?<path>.+)$/m.exec(readFileSync(dot, 'utf8'));
    return link ? resolve(root, link.groups.path.trim()) : null;
  } catch {
    return null;
  }
}

function entries(dir) {
  try { return readdirSync(dir, { withFileTypes: true }); } catch { return []; }
}

const locksIn = (dir, deep) => entries(dir).flatMap((e) => {
  const path = join(dir, e.name);
  if (e.isDirectory()) return deep ? locksIn(path, deep) : [];
  return LOCK.test(e.name) ? [path] : [];
});

// A submodule's git dir is the folder under modules/ that holds a HEAD; its name may contain slashes.
function moduleDirs(dir, depth) {
  return entries(dir).filter((e) => e.isDirectory()).flatMap((e) => {
    const path = join(dir, e.name);
    if (existsSync(join(path, 'HEAD'))) return [path, ...moduleDirs(join(path, 'modules'), depth - 1)];
    return depth > 1 ? moduleDirs(path, depth - 1) : [];
  });
}

function oldLocks(dir, now) {
  return [dir, ...moduleDirs(join(dir, 'modules'), MODULE_DEPTH)]
    .flatMap((d) => [...locksIn(d, false), ...locksIn(join(d, 'refs'), true)])
    .flatMap((path) => {
      try {
        const { mtimeMs } = statSync(path);
        return now - mtimeMs >= MIN_AGE_MS ? [{ path, mtimeMs }] : [];
      } catch {
        return [];
      }
    });
}

export function parseWindowsProcesses(text) {
  return String(text).split(/\r?\n/).flatMap((line) => {
    const m = /^(?<started>\d+)\t(?<cmd>.*)$/.exec(line);
    return m ? [{ startedMs: Number(m.groups.started), cmd: m.groups.cmd }] : [];
  });
}

function elapsedMs(etime) {
  const [clock, days] = etime.split('-').reverse();
  const [s, m, h = 0] = clock.split(':').reverse().map(Number);
  return Number(days || 0) * DAY_MS + h * HOUR_MS + m * MINUTE_MS + s * SECOND_MS;
}

export function parsePosixProcesses(text, now) {
  return String(text).split('\n').flatMap((line) => {
    const m = /^\s*(?<etime>(?:\d+-)?(?:\d+:)?\d+:\d+)\s+(?<cmd>(?<exe>\S+).*)$/.exec(line);
    if (!m || !/^git(-.*)?$/.test(basename(m.groups.exe))) return [];
    return [{ startedMs: now - elapsedMs(m.groups.etime), cmd: m.groups.cmd }];
  });
}

const WINDOWS_LIST = [
  "$ErrorActionPreference = 'Stop';",
  "Get-CimInstance Win32_Process -Filter \"Name LIKE 'git%.exe'\" | ForEach-Object {",
  '$t = if ($_.CreationDate) { ([DateTimeOffset]$_.CreationDate).ToUnixTimeMilliseconds() } else { 0 };',
  '"$t`t$($_.CommandLine)" }',
].join(' ');

function liveGitProcesses(now) {
  const win = process.platform === 'win32';
  const r = win
    ? spawnSync('powershell', ['-NoProfile', '-NonInteractive', '-Command', WINDOWS_LIST], { encoding: 'utf8', windowsHide: true, timeout: LIST_TIMEOUT_MS })
    : spawnSync('ps', ['-A', '-o', 'etime=,args='], { encoding: 'utf8', timeout: LIST_TIMEOUT_MS });
  if (r.error || r.status !== 0) return null;
  return win ? parseWindowsProcesses(r.stdout) : parsePosixProcesses(r.stdout, now);
}

function age(ms) {
  if (ms >= DAY_MS) return `${Math.floor(ms / DAY_MS)} days`;
  if (ms >= HOUR_MS) return `${Math.floor(ms / HOUR_MS)} hours`;
  return `${Math.floor(ms / MINUTE_MS)} minutes`;
}

export function staleLockLines(root, { now = Date.now(), processes = () => liveGitProcesses(now) } = {}) {
  const dir = gitDir(root);
  const old = dir ? oldLocks(dir, now) : [];
  if (!old.length) return [];
  const live = processes();
  if (!live) return [];
  const holders = live.filter((p) => !HOLDS_NO_LOCK.test(p.cmd));
  const stale = old
    .filter((l) => !holders.some((p) => p.startedMs <= l.mtimeMs + CLOCK_SLACK_MS))
    .sort((a, b) => Number(basename(b.path) === 'index.lock') - Number(basename(a.path) === 'index.lock'));
  if (!stale.length) return [];
  const lines = [`!! STALE GIT LOCK: ${stale.length} lock file(s) in ${root} that no running git process can hold. An index.lock blocks staging and committing. Look at each, confirm git is idle, then delete that one file by name:`];
  for (const l of stale.slice(0, SHOWN)) lines.push(`  ${l.path} (${age(now - l.mtimeMs)} old)`);
  if (stale.length > SHOWN) lines.push(`  and ${stale.length - SHOWN} more`);
  return lines;
}
