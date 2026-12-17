// framework-drift/census.mjs — the framework checkouts of this machine that hold work origin/main does not (KIT-D202, KIT-D203),
// and the lines that name them. Read only.
//
//   driftCensus({ checkouts, read, clock, budgetMs }) -> { drifted: [drift], unread: n, unverified: [path] }
//     checkouts are read in order until budgetMs has passed on `clock`; the rest count as unread; a checkout whose `.git` is not
//     verified (state.mjs) is listed in `unverified` and never run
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
  let unread = 0;
  for (const { framework, path } of checkouts) {
    if (clock() - started > budgetMs) { unread += 1; continue; }
    try {
      const drift = read(path);
      if (drift.unverified) unverified.push(path);
      else if (drift.drifted) drifted.push({ ...drift, framework });
    } catch {
      unread += 1;
    }
  }
  return { drifted, unread, unverified };
}

function holdings(drift) {
  const parts = [];
  if (drift.trackedEdits.length) parts.push(plural(drift.trackedEdits.length, 'tracked edit'));
  if (drift.untracked.length) parts.push(plural(drift.untracked.length, 'untracked file'));
  if (drift.localCommits.length) parts.push(`${plural(drift.localCommits.length, 'local commit')} not on origin/main`);
  if (drift.stashes.length) parts.push(plural(drift.stashes.length, 'stash', 'stashes'));
  return parts.join(', ');
}

export function driftLines({ drifted, unread, unverified = [] }, { now = Date.now() } = {}) {
  if (!drifted.length && !unread && !unverified.length) return [];
  const rows = drifted.slice(0, SHOWN_CHECKOUTS).map((d) => `  ${d.path.replace(/\\/g, '/')} (${d.framework}): ${holdings(d)}${d.sinceMs === null ? '' : `; oldest ${ageText(now - d.sinceMs)}`}`);
  const more = drifted.length > SHOWN_CHECKOUTS ? [`  +${drifted.length - SHOWN_CHECKOUTS} more`] : [];
  const lines = [];
  if (drifted.length) lines.push(`${plural(drifted.length, 'framework checkout')} on this machine hold work origin/main lacks; reconcile each onto the framework's main, never set it aside:`, ...rows, ...more);
  if (unread) lines.push(`  ${plural(unread, 'checkout')} not read (time budget or a git failure)`);
  if (unverified.length) lines.push(`  ${plural(unverified.length, 'folder')} named like the framework not read (unverified: its .git is not a directory or a pointer inside its parent, or its config holds a key that can name a program):${unverified.slice(0, SHOWN_CHECKOUTS).map((p) => p.replace(/\\/g, '/')).join(', ')}`);
  return lines;
}
