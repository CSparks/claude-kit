// build-probes.mjs — two machine facts the build budget reads while a build waits (KIT-D135).
//
//   commitFreeBytes()        -> free commit-limit memory in bytes, null where the OS gives none
//   commitFreeFor(holds, probes?) -> the reading the grant and the wait reason use: Infinity with no hold or no reading
//   gameRunning(patterns)    -> true while a process whose image name matches a pattern runs (a game or UAT session)
//   probeOutput(cmd, args, { timeoutMs? }) -> the stdout of a probe command, null when it fails or runs past timeoutMs
// Both facts are cached for PROBE_TTL_MS: a waiting build polls twice a second and a probe spawns a process. A probe ends at
// PROBE_TIMEOUT_MS (the child is killed), because a waiting build reads it inside its queue poll and the first build of the
// queue that fits must start itself: one poll stuck in a probe holds up every build behind it (KIT-T1996). A failed or timed
// out read keeps the last good reading.

import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { builtName } from './test-exe-copy.mjs';

const PROBE_TTL_MS = 5000;
export const PROBE_TIMEOUT_MS = 15000;
const KIB = 1024;
const WINDOWS_COMMIT = '(Get-CimInstance Win32_OperatingSystem).FreeVirtualMemory';
const cache = new Map();

function cached(key, read) {
  const hit = cache.get(key);
  if (hit && Date.now() - hit.at < PROBE_TTL_MS) return hit.value;
  const fresh = read();
  const value = fresh === null && hit ? hit.value : fresh;
  cache.set(key, { at: Date.now(), value });
  return value;
}

export function probeOutput(cmd, args, { timeoutMs = PROBE_TIMEOUT_MS } = {}) {
  try {
    return execFileSync(cmd, args, { encoding: 'utf8', windowsHide: true, stdio: ['ignore', 'pipe', 'ignore'], timeout: timeoutMs });
  } catch { return null; }
}

function readCommitFree() {
  if (process.platform === 'win32') {
    const out = probeOutput('powershell', ['-NoProfile', '-Command', WINDOWS_COMMIT]);
    return out === null ? null : Number(out) * KIB;
  }
  try {
    const meminfo = readFileSync('/proc/meminfo', 'utf8');
    const kib = (key) => Number(new RegExp(`^${key}:\\s+(\\d+)`, 'm').exec(meminfo)?.[1]);
    const free = (kib('CommitLimit') - kib('Committed_AS')) * KIB;
    return Number.isFinite(free) ? free : null;
  } catch { return null; }
}

export const commitFreeBytes = () => (process.env.CLAUDE_KIT_COMMIT_FREE_BYTES ? Number(process.env.CLAUDE_KIT_COMMIT_FREE_BYTES) : cached('commit', readCommitFree));

/** The free commit memory the grant weighs beside `holds`: unread (Infinity) on an idle machine, `probes.commitFreeBytes` in tests. */
export const commitFreeFor = (holds, probes = {}) => (probes.commitFreeBytes ? probes.commitFreeBytes() : holds.length ? commitFreeBytes() : null) ?? Infinity;

function imageNames() {
  if (process.platform === 'win32') {
    const out = probeOutput('tasklist', ['/fo', 'csv', '/nh']);
    return out === null ? null : out.split(/\r?\n/).map((l) => /^"([^"]+)"/.exec(l)?.[1]).filter(Boolean);
  }
  const out = probeOutput('ps', ['-axo', 'comm=']);
  return out === null ? null : out.split('\n').map((l) => l.trim().split('/').pop());
}

export function gameRunning(patterns) {
  if (process.env.CLAUDE_KIT_GAME_RUNNING) return process.env.CLAUDE_KIT_GAME_RUNNING === '1';
  const res = patterns.map((p) => new RegExp(p, 'i'));
  if (!res.length) return false;
  return (cached('names', imageNames) ?? []).some((n) => res.some((re) => re.test(builtName(n))));
}
