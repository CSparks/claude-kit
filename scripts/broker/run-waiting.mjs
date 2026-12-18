// run-waiting.mjs — which builds of a detached run wait for cores, and which run (KIT-T2110, on KIT-T1804's rule: only real queue time
// goes uncounted against the run's limit).
// The worker names a folder in the run's waiting env; each gated build of the run keeps one file there, named by its pid, whose text
// says whether the build waits in the queue or holds cores and runs. The run's clock stops only while at least one live build exists and
// every live build waits; a file whose pid is gone is ignored (and removed), so a build killed mid-queue never pauses the clock.
//
//   recordBuild(dir, state, pid?)        -> write this build's file: BUILD_STATE.WAITING or BUILD_STATE.RUNNING
//   readWaiting(dir, { alive?, rm? })    -> { waiting, since }: the run is paused now, and the oldest mtime (ms) of a waiting build, 0 when none
//   pidAlive(pid)                        -> true when a process with that pid exists

import { mkdirSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

export const BUILD_STATE = { WAITING: 'waiting', RUNNING: 'running' };

export function pidAlive(pid) {
  try { process.kill(pid, 0); return true; } catch (e) { return e.code === 'EPERM'; }
}

export function recordBuild(dir, state, pid = process.pid) {
  try {
    mkdirSync(dir, { recursive: true });
    writeFileSync(join(dir, String(pid)), state);
  } catch { /* the run's clock then counts the time as running */ }
}

const read = (file) => { try { return readFileSync(file, 'utf8'); } catch { return ''; } };
const mtimeMs = (file) => { try { return statSync(file).mtimeMs; } catch { return 0; } };

export function readWaiting(dir, { alive = pidAlive, rm = (file) => rmSync(file, { force: true }) } = {}) {
  let names = [];
  try { names = readdirSync(dir); } catch { return { waiting: false, since: 0 }; }
  const live = [];
  for (const name of names) {
    const file = join(dir, name);
    if (alive(Number(name))) live.push({ state: read(file), since: mtimeMs(file) });
    else rm(file);
  }
  const waiting = live.length > 0 && live.every((b) => b.state === BUILD_STATE.WAITING);
  return { waiting, since: waiting ? Math.min(...live.map((b) => b.since)) : 0 };
}
