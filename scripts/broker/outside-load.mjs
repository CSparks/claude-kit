// outside-load.mjs — the programs that use many cores and that no held build started (KIT-T2443). The budget counts only the
// builds that went through the queue. The kit runs those below normal priority, so a heavy program outside it takes the cores
// they were charged for, and a readout of the queue alone blames the queue.
//
//   outsideLoad(before, after, elapsedMs, ownPids) -> [{ name, pids, cores }] busiest first, processes of one name added up;
//     only those of at least HEAVY_CORES, none under a pid of `ownPids`
//   sampleOutside({ ownPids(), list?, sleep?, now? }) -> the same from two process lists SAMPLE_MS apart; `ownPids` is asked
//     after the second, so a build that started meanwhile is not called outside
//   outsideLines(found) -> the readout's lines, [] when there is none

import { cpuByPid, treeOf } from './build-progress.mjs';
import { listProcesses } from './build-contention.mjs';

export const HEAVY_CORES = 2;
const SAMPLE_MS = 1000;
const MAX_PIDS = 3;
// Windows lists the idle time of the machine as a process.
const IDLE = /^System Idle Process$/i;
const sleepMs = (ms) => Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, ms);

export function outsideLoad(before, after, elapsedMs, ownPids) {
  const own = new Set(ownPids.flatMap((pid) => treeOf(after, pid).map((r) => r.pid)));
  const used = cpuByPid(before);
  const byName = new Map();
  for (const p of after) {
    // A process that began between the samples shows CPU time, never a rate.
    if (own.has(p.pid) || IDLE.test(p.name) || !used.has(p.pid)) continue;
    const cores = Math.max(0, p.cpuMs - used.get(p.pid)) / elapsedMs;
    const found = byName.get(p.name) || { name: p.name, pids: [], cores: 0 };
    if (cores > 0) byName.set(p.name, { ...found, pids: [...found.pids, { pid: p.pid, cores }], cores: found.cores + cores });
  }
  return [...byName.values()].filter((f) => f.cores >= HEAVY_CORES).sort((a, b) => b.cores - a.cores)
    .map((f) => ({ ...f, pids: f.pids.sort((a, b) => b.cores - a.cores).map((p) => p.pid) }));
}

export function sampleOutside({ ownPids, list = listProcesses, sleep = sleepMs, now = Date.now }) {
  const before = list();
  const at = now();
  sleep(SAMPLE_MS);
  const after = list();
  return before.length && after.length ? outsideLoad(before, after, now() - at, ownPids()) : [];
}

const named = ({ name, pids, cores }) => `  ${cores.toFixed(1)} cores  ${name} (pid ${pids.slice(0, MAX_PIDS).join(', ')}${pids.length > MAX_PIDS ? ` and ${pids.length - MAX_PIDS} more` : ''})`;

export const outsideLines = (found) => (found.length
  ? ['outside the budget, started by no build above and not counted in it; builds run below normal priority and get what these leave:', ...found.map(named)]
  : []);
