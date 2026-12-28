// runtime-publish-guard.mjs — what keeps one publish from damaging another (KIT-T737).
//
//   withPublishLock(runtimeRoot, fn) -> fn()'s result; one publish per runtime directory. The lock records the
//     holder's pid, command line, working directory and parent pid. A live holder makes this call throw naming
//     them and its age; a holder whose pid is dead, or reused by a process that is not a publish, is taken over
//     by this call; the lock is released when fn returns or throws
//   stopProcessesUnder(dir | dirs)   -> one process scan stops every process whose command line names a directory (a q-server a
//     test run left in an export), so the export can be deleted
//   stopPatterns(dirs, platform?)    -> the patterns that scan matches command lines with: a whole folder, never a name's start
//   gitOrThrow(dir, args)           -> runs git in `dir`; a failure throws with git's own stderr
//   CHILD_OPTIONS                    -> spawn options every publish child takes: windowsHide gives the child a console of its
//     own, so it survives the harness detaching the parent's console (exit 3221225794, 0xC0000142)
//   sweepScratch(parent, { isAlive }) -> removes the `.kit-verify-<sha>-<pid>` copies in `parent` whose publish is dead;
//     returns the names removed

import { existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { hostname } from 'node:os';
import { join } from 'node:path';
import { spawnSync } from 'node:child_process';
import { processInfo } from './process-info.mjs';

const LOCK = 'publish.lock';
const PUBLISH_COMMAND = /publish/i;
const MS_PER_MINUTE = 60000;
const TAKEOVER_ATTEMPTS = 2;
const STDERR_SHOWN = 600;
const SCRATCH = /^\.kit-verify-[0-9a-f]+-(\d+)$/;
const SCRATCH_RM_RETRIES = 10;
const SCRATCH_RM_DELAY_MS = 300;

export const CHILD_OPTIONS = { windowsHide: true };

export const alive = (pid) => {
  try { process.kill(pid, 0); return true; } catch (e) { return e.code === 'EPERM'; }
};

export function sweepScratch(parent, { isAlive = alive } = {}) {
  if (!existsSync(parent)) return [];
  const dead = readdirSync(parent).filter((name) => {
    const m = SCRATCH.exec(name);
    return m && !isAlive(Number(m[1]));
  });
  if (!dead.length) return [];
  stopProcessesUnder(dead.map((name) => join(parent, name)));
  const removed = [];
  for (const name of dead) {
    try {
      rmSync(join(parent, name), { recursive: true, force: true, maxRetries: SCRATCH_RM_RETRIES, retryDelay: SCRATCH_RM_DELAY_MS });
      removed.push(name);
    } catch { /* a copy still held is swept on the next run */ }
  }
  return removed;
}

const holderOf = (path) => {
  try { return JSON.parse(readFileSync(path, 'utf8')); } catch { return null; }
};

const ownRecord = () => ({ pid: process.pid, host: hostname(), since: new Date().toISOString(), cwd: process.cwd(), command: process.argv.slice(1).join(' '), parentPid: process.ppid });

// A holder is live while its pid answers and, when the process scan can read it, the process still runs a publish
// (a dead publisher's pid reused by an unrelated process does not hold the lock).
function liveHolder(holder) {
  if (!holder || holder.host !== hostname() || !Number.isInteger(holder.pid) || !alive(holder.pid)) return null;
  const info = processInfo(holder.pid);
  return !info || PUBLISH_COMMAND.test(info.command) ? { info } : null;
}

function refusal(path, holder, { info }) {
  const minutes = Math.round((Date.now() - Date.parse(holder.since)) / MS_PER_MINUTE);
  const parentPid = info?.parentPid ?? holder.parentPid;
  const parent = Number.isInteger(parentPid) ? processInfo(parentPid) : null;
  const facts = [
    `pid ${holder.pid}`,
    `since ${holder.since}${Number.isFinite(minutes) ? `, ${minutes} min ago` : ''}`,
    `command "${info?.command ?? holder.command ?? 'unknown'}"`,
    ...(holder.cwd ? [`started in ${holder.cwd}`] : []),
    ...(Number.isInteger(parentPid) ? [`parent pid ${parentPid}${parent ? ` "${parent.command}"` : ''}`] : []),
  ];
  return `another publish holds ${path} (${facts.join('; ')}); wait for it to finish`;
}

export function withPublishLock(runtimeRoot, fn) {
  mkdirSync(runtimeRoot, { recursive: true });
  const path = join(runtimeRoot, LOCK);
  let taken = false;
  for (let attempt = 0; attempt < TAKEOVER_ATTEMPTS && !taken; attempt++) {
    try {
      writeFileSync(path, JSON.stringify(ownRecord()), { flag: 'wx' });
      taken = true;
    } catch (e) {
      if (e.code !== 'EEXIST') throw e;
      const holder = holderOf(path);
      const live = liveHolder(holder);
      if (live) throw new Error(refusal(path, holder, live));
      rmSync(path, { force: true });
    }
  }
  if (!taken) throw new Error(`could not take ${path}`);
  try {
    return fn();
  } finally {
    rmSync(path, { force: true });
  }
}

// What may follow a folder on a command line that names it: a separator, a quote, white space or the end. The curly quotes
// count because PowerShell reads them as quotes.
const WIN_END = '(?=$|[\\\\/\\s\\x22\\x27\\u2018-\\u201f])';
const POSIX_END = '([/\\[:space:]"\']|‘|’|‚|‛|“|”|„|‟|$)';
const REGEX_SPECIAL = /[\\^$.|?*+(){[]/g;

// One pattern per folder, matching whole path parts only: .NET syntax on Windows, POSIX extended (pkill) elsewhere. A folder
// that is empty once its trailing separators are gone matches nothing, never everything.
export const stopPatterns = (dirs, platform = process.platform) => dirs
  .map((dir) => String(dir).replace(/[\\/]+$/, ''))
  .filter(Boolean)
  .map((dir) => dir.replace(REGEX_SPECIAL, '\\$&') + (platform === 'win32' ? WIN_END : POSIX_END));

// Constant text: the patterns and the caller's pid reach it through the environment.
const WIN_STOP = "$ps = @($env:KIT_STOP_PATTERNS -split '\\n' | Where-Object { $_ }); $me = [int]$env:KIT_STOP_SELF; Get-CimInstance Win32_Process | Where-Object { $c = $_.CommandLine; $_.ProcessId -ne $me -and $_.ProcessId -ne $PID -and $c -and ($ps | Where-Object { [regex]::IsMatch($c, $_, 'IgnoreCase, CultureInvariant') }) } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }";

export function stopProcessesUnder(dirOrDirs) {
  const patterns = stopPatterns([dirOrDirs].flat());
  if (!patterns.length) return;
  if (process.platform === 'win32') {
    const env = { ...process.env, KIT_STOP_PATTERNS: patterns.join('\n'), KIT_STOP_SELF: String(process.pid) };
    spawnSync('powershell', ['-NoProfile', '-Command', WIN_STOP], { stdio: 'ignore', env, windowsHide: true });
  } else for (const pattern of patterns) spawnSync('pkill', ['-f', '--', pattern], { stdio: 'ignore', windowsHide: true });
}

export function gitOrThrow(dir, args) {
  const r = spawnSync('git', ['-c', 'user.email=publish@kit', '-c', 'user.name=publish', '-c', 'commit.gpgsign=false', '-c', 'core.autocrlf=false', ...args], { cwd: dir, encoding: 'utf8', windowsHide: true });
  if (r.status !== 0) throw new Error(`git ${args[0]} failed in ${dir} (exit ${r.status ?? r.error?.message}): ${String(r.stderr || r.stdout || '').trim().slice(0, STDERR_SHOWN)}`);
  return r.stdout;
}
