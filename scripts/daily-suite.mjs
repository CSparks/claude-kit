// daily-suite.mjs — the once-a-day full-suite run of rapid-game, on a quiet machine, through the broker's suite runner.
// It waits while another cargo build or test runs and cancels itself when one starts, until the window closes.
//   dailySuite({ root? }) -> { status, line }   status: no-project | no-script | not-quiet | unchanged | skipped | passed | failed
// Each call appends one line to `<sweep home>/daily-suite.log`.

import { appendFileSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { readRegistry } from '../hooks/lib/registry.mjs';
import { sweepHome } from './build-sweep/receipt.mjs';
import { foreignBuilds, listProcesses } from './broker/build-contention.mjs';
import { readBrokerConfig } from './broker/config.mjs';
import { fileBugViaCap } from './broker/deferred.mjs';
import { revParse } from './broker/git.mjs';
import { runSuite, suiteState } from './broker/suite.mjs';

export const PROJECT = 'rapid-game';
export const SUITE_SCRIPTS = ['check:full', 'check:all'];
const MINUTE_MS = 60_000;
const WINDOW_MS = 5 * 60 * MINUTE_MS;
const QUIET_RETRY_MS = 5 * MINUTE_MS;
const WATCH_MS = MINUTE_MS;
const SHORT_SHA_CHARS = 7;

const othersBuildingNow = () => foreignBuilds(listProcesses(), [process.pid]).length > 0;
const blockFor = (ms) => Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, ms);

function suiteScript(root) {
  let scripts = {};
  try { scripts = JSON.parse(readFileSync(join(root, 'package.json'), 'utf8')).scripts || {}; } catch { return null; }
  return SUITE_SCRIPTS.find((name) => scripts[name]) || null;
}

function configFor(root, script) {
  return {
    ...readBrokerConfig(root),
    lane: null, landGate: 'check', suite: [`npm run ${script}`],
    suiteSchedule: 'nightly', nightly: [], scheduledChecks: [], suitePartitions: 1,
  };
}

// True once another build runs or the window closed; the machine is sampled at most every WATCH_MS.
function interruption({ othersBuilding, clock, deadline }) {
  let nextSample = clock() + WATCH_MS;
  let hit = false;
  return () => {
    if (hit || clock() < nextSample) return hit;
    nextSample = clock() + WATCH_MS;
    hit = othersBuilding() || clock() >= deadline;
    return hit;
  };
}

function attempt(cfg, deps) {
  const { root, othersBuilding, sleep, clock, fileBug, pollMs } = deps;
  const deadline = clock() + WINDOW_MS;
  for (;;) {
    while (othersBuilding()) {
      if (clock() + QUIET_RETRY_MS >= deadline) return { status: 'not-quiet' };
      sleep(QUIET_RETRY_MS);
    }
    const run = runSuite(cfg, { fileBug, pollMs, scheduled: true, cancelWhen: interruption({ othersBuilding, clock, deadline }) });
    if (!run) return { status: suiteState(cfg).lastRun === revParse(root, 'HEAD') ? 'unchanged' : 'skipped' };
    if (!run.cancelled) return { status: run.status, sha: run.sha };
    if (clock() + QUIET_RETRY_MS >= deadline) return { status: 'not-quiet' };
    sleep(QUIET_RETRY_MS);
  }
}

export function dailySuite({
  root = readRegistry().projects[PROJECT], fileBug = fileBugViaCap, othersBuilding = othersBuildingNow,
  sleep = blockFor, clock = Date.now, pollMs,
} = {}) {
  const report = (status, detail = '') => {
    const line = `daily suite ${PROJECT}: ${status}${detail}`;
    appendFileSync(join(sweepHome(), 'daily-suite.log'), `${new Date().toISOString()} ${line}\n`);
    return { status, line };
  };
  if (!root) return report('no-project', ` (no "${PROJECT}" in the kit registry)`);
  const script = suiteScript(root);
  if (!script) return report('no-script', ` (package.json has none of ${SUITE_SCRIPTS.join(', ')})`);
  process.env.RG_UNATTENDED = '1';
  const out = attempt(configFor(root, script), { root, fileBug, othersBuilding, sleep, clock, pollMs });
  return report(out.status, ` (npm run ${script}${out.sha ? ` at ${out.sha.slice(0, SHORT_SHA_CHARS)}` : ''})`);
}
