// queue-timeout.mjs — a gated build that gave up waiting in the budget queue never started (KIT-T1707).
// build-run.mjs exits EXIT_QUEUED, but a `builds --run` command that pipes or chains the tool hides that exit, so the run would
// read as exit 0. build-run.mjs therefore leaves two traces: the give-up line in the output and, when the run's worker named a
// file in QUEUED_ENV, that file. The worker reads both at the end (neverStarted) and records the run as `queued-timeout`.
//
//   markWaiting(env) / clearWaiting(env) -> this build's file in the worker's waiting folder says it waits in the queue / holds cores;
//                                    the worker does not count the time against the run's limit while every live build of the run
//                                    waits (run-waiting.mjs, detached-run.mjs, KIT-T1804, KIT-T2110)
//   notBuiltLine(why)              -> the last line of a build that did not run
//   queuedGiveUpLine(seconds)      -> that line for a queue wait that ended
//   noteGiveUp(env)                -> touches the worker's marker file, if the worker named one
//   neverStarted(outFile, marker)  -> true when the run's marker file exists or its output carries the give-up line

import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { BUILD_STATE, recordBuild } from './run-waiting.mjs';

export const EXIT_QUEUED = 75;
export const QUEUED_ENV = 'CLAUDE_KIT_RUN_QUEUED_FILE';
export const QUEUED_STATUS = 'queued-timeout';
export const NEVER_STARTED_TEXT = 'never started (still queued for cores when its queue wait ended): run it again';

// A queue give-up and a refused target folder end the output with this line. It opens with `error:` so a filter that keeps
// compiler errors keeps it too (KIT-T2170).
const NOT_BUILT = 'error: [build-budget] NOT BUILT';
const GIVE_UP_LINE = /^error: \[build-budget\] NOT BUILT: still queued after \d+s, not started/m;

export const notBuiltLine = (why) => `${NOT_BUILT}: ${why}. Any binary already there is the OLD one: do not run or measure it.`;
export const queuedGiveUpLine = (seconds) => notBuiltLine(`still queued after ${seconds}s, not started; run again when cores free up`);

/** A detached run's worker names a folder in WAITING_ENV; each build of the run keeps its own file there (run-waiting.mjs). */
export const WAITING_ENV = 'CLAUDE_KIT_RUN_WAITING_DIR';

export function markWaiting(env = process.env) {
  if (env[WAITING_ENV]) recordBuild(env[WAITING_ENV], BUILD_STATE.WAITING);
}

export function clearWaiting(env = process.env) {
  if (env[WAITING_ENV]) recordBuild(env[WAITING_ENV], BUILD_STATE.RUNNING);
}

export function noteGiveUp(env = process.env) {
  try { if (env[QUEUED_ENV]) writeFileSync(env[QUEUED_ENV], ''); } catch { /* the output line still tells */ }
}

export function neverStarted(outFile, marker) {
  if (marker && existsSync(marker)) return true;
  try { return GIVE_UP_LINE.test(readFileSync(outFile, 'utf8')); } catch { return false; }
}
