// run-window.mjs — the end of a `builds --run` call's wait window, handed to the command (KIT-T2012).
// The launcher waits once, up to waitWindow(flags) seconds (wait-limits.mjs); a unit still running at that end leaves the caller with
// "still running" and a handoff. A long-run runner (a feed or census loop that starts one unit after another) reads the end and stops
// starting a unit that cannot finish before it, so the whole run ends inside the window.
//
//   WINDOW_END_ENV                     the variable the command's environment carries: whole epoch seconds, absent when no window
//   windowEnv(startedAt, windowS)      -> { [WINDOW_END_ENV]: '<epoch seconds>' } | {}   what the worker adds to the command's env
//   windowLeftS(env?, now?)            -> seconds left in the window, never negative | null when the env names none
//   unitFits(expectedS, env?, now?)    -> true when a unit expected to take expectedS seconds ends inside the window (or no window)
//
// A runner in any language reads WINDOW_END_ENV and compares it to the clock before each unit; windowLeftS and unitFits are the same
// check for a node runner.

import { RUN_WINDOW_END_ENV } from '../../hooks/lib/builds-run-usage.mjs';

export const WINDOW_END_ENV = RUN_WINDOW_END_ENV;
const MS_PER_SECOND = 1000;

export function windowEnv(startedAt, windowS) {
  if (!(Number(windowS) > 0)) return {};
  return { [WINDOW_END_ENV]: String(Math.floor(Date.parse(startedAt) / MS_PER_SECOND) + Number(windowS)) };
}

export function windowLeftS(env = process.env, now = Date.now) {
  const end = Number(env[WINDOW_END_ENV]);
  if (!Number.isFinite(end) || end <= 0) return null;
  return Math.max(0, Math.floor(end - now() / MS_PER_SECOND));
}

export function unitFits(expectedS, env = process.env, now = Date.now) {
  const left = windowLeftS(env, now);
  return left === null || expectedS <= left;
}
