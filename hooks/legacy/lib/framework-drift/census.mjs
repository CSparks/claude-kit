// framework-drift/census.mjs — the framework checkouts of this machine that hold work origin/main does not (KIT-D202, KIT-D203),
// and the lines that name them. Read only.
//
//   driftCensus({ checkouts, read, clock, budgetMs }) -> { drifted: [drift], unread: n, unverified: [path], unregistered: [path] }
//     checkouts are read in order until budgetMs has passed on `clock`; the rest count as unread; git runs only in a checkout
//     whose `registered` is true (discover.mjs): any other is listed in `unregistered` and never run (KIT-T2037); a registered
//     checkout whose `.git` or git config is not verified (state.mjs, safe-git.mjs) is listed in `unverified` and not run either (KIT-T2052)
//   driftLines(census, { now }) -> [line]   [] when nothing drifted and nothing went unread

import { ageText } from '../framework-pin/render.mjs';
import { frameworkCheckouts } from './discover.mjs';
import { readDrift } from './state.mjs';

const BUDGET_MS = 12_000;
const SHOWN_CHECKOUTS = 8;
const plural = (n, word, many = `${word}s`) => `${n} ${n === 1 ? word : many}`;

export function driftCensus({ checkouts = frameworkCheckouts(), read = readDrift, clock = Date.now, budgetMs = BUDGET_MS } = {}) {
  const started = clock();
  const drifted = [];
  const unverified = [];
  const unregistered = [];
  let unread = 0;
  for (const { framework, path, registered } of checkouts) {
    if (registered !== true) { unregistered.push(path); continue; }
    if (clock() - started > budgetMs) { unread += 1; continue; }
    try {
      const drift = read(path);
      if (drift.unverified) unverified.push(path);
      else if (drift.drifted) drifted.push({ ...drift, framework });
    } catch {
      unread += 1;
    }
  }
  return { drifted, unread, unverified, unregistered };
}

function holdings(drift) {
  const parts = [];
  if (drift.trackedEdits.length) parts.push(plural(drift.trackedEdits.length, 'tracked edit'));
  if (drift.untracked.length) parts.push(plural(drift.untracked.length, 'untracked file'));
  if (drift.localCommits.length) parts.push(`${plural(drift.localCommits.length, 'local commit')} not on origin/main`);
  if (drift.stashes.length) parts.push(plural(drift.stashes.length, 'stash', 'stashes'));
  return parts.join(', ');
}

export function driftLines({ drifted, unread, unverified = [], unregistered = [] }, { now = Date.now() } = {}) {
  if (!drifted.length && !unread && !unregistered.length && !unverified.length) return [];
  const named = (paths) => paths.slice(0, SHOWN_CHECKOUTS).map((p) => p.replace(/\\/g, '/')).join(', ');
  const rows = drifted.slice(0, SHOWN_CHECKOUTS).map((d) => `  ${d.path.replace(/\\/g, '/')} (${d.framework}): ${holdings(d)}${d.sinceMs === null ? '' : `; oldest ${ageText(now - d.sinceMs)}`}`);
  const more = drifted.length > SHOWN_CHECKOUTS ? [`  +${drifted.length - SHOWN_CHECKOUTS} more`] : [];
  const lines = [];
  if (drifted.length) lines.push(`${plural(drifted.length, 'framework checkout')} on this machine hold work origin/main lacks; reconcile each onto the framework's main, never set it aside:`, ...rows, ...more);
  if (unread) lines.push(`  ${plural(unread, 'checkout')} not read (time budget or a git failure)`);
  if (unregistered.length) lines.push(`  ${plural(unregistered.length, 'folder')} named like the framework not read (not a registered project's own folder or real submodule; register the project to read it): ${named(unregistered)}`);
  if (unverified.length) lines.push(`  ${plural(unverified.length, 'registered checkout')} unverified, not read (its git config holds a key git could run a program from, or its .git is not a directory or a pointer inside its parent): ${named(unverified)}`);
  return lines;
}
