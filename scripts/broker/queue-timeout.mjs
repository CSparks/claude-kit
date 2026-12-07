// queue-timeout.mjs — a gated build that gave up waiting in the budget queue never started (KIT-T1707).
// build-run.mjs exits EXIT_QUEUED, but a `builds --run` command that pipes or chains the tool hides that exit, so the run would
// read as exit 0. build-run.mjs therefore leaves two traces: the give-up line in the output and, when the run's worker named a
// file in QUEUED_ENV, that file. The worker reads both at the end (neverStarted) and records the run as `queued-timeout`.
//
//   markWaiting(env) / clearWaiting(env) -> touch / remove the worker's waiting file while a build waits in the queue; the worker
//                                    does not count that time against the run's limit (detached-run.mjs, KIT-T1804)
//   queuedGiveUpLine(seconds)      -> the line build-run.mjs prints
//   noteGiveUp(env)                -> touches the worker's marker file, if the worker named one
//   neverStarted(outFile, marker)  -> true when the run's marker file exists or its output carries the give-up line

import { existsSync, readFileSync, rmSync, writeFileSync } from 'node:fs';

export const EXIT_QUEUED = 75;
export const QUEUED_ENV = 'CLAUDE_KIT_RUN_QUEUED_FILE';
export const QUEUED_STATUS = 'queued-timeout';
export const NEVER_STARTED_TEXT = 'never started (still queued for cores when its queue wait ended): run it again';

const GIVE_UP_LINE = /^\[build-budget\] still queued after \d+s, not started/m;

export const queuedGiveUpLine = (seconds) => `[build-budget] still queued after ${seconds}s, not started; run again when cores free up`;

/** A detached run's worker names a file in WAITING_ENV; the build runner keeps it in place while it waits in the queue. */
export const WAITING_ENV = 'CLAUDE_KIT_RUN_WAITING_FILE';

export function markWaiting(env = process.env) {
  try { if (env[WAITING_ENV]) writeFileSync(env[WAITING_ENV], ''); } catch { /* the run's limit then counts the wait */ }
}

export function clearWaiting(env = process.env) {
  try { if (env[WAITING_ENV]) rmSync(env[WAITING_ENV], { force: true }); } catch { /* the worker stops counting at the next tick anyway */ }
}

export function noteGiveUp(env = process.env) {
  try { if (env[QUEUED_ENV]) writeFileSync(env[QUEUED_ENV], ''); } catch { /* the output line still tells */ }
}

export function neverStarted(outFile, marker) {
  if (marker && existsSync(marker)) return true;
  try { return GIVE_UP_LINE.test(readFileSync(outFile, 'utf8')); } catch { return false; }
}
