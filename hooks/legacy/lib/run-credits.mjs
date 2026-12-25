// run-credits.mjs — what a finished broker run (`builds --run`, scripts/broker/detached-run.mjs) proves about the crates it
// compiled (KIT-T1663, KIT-T1924). The run's record, not its output, says what ran and how it ended; a record with
// `pipefail: true` (the worker confirmed `set -o pipefail` applied) lets an exit of 0 speak for every stage of a pipeline too.
//
//   runCredit(record)                 -> { scope, ts } when the run ended green over every cargo compile in its command, else null;
//                                        ts is when the run started: an edit made after it began stays unverified
//   writerRunCredits(trees, writer)   -> [{ w, ok: true, scope, ts, id }] the credits of every run the writer started under `trees`
//   liveRunCredit(record, now?)       -> { scope, ts } when the run is still going, within its limits, over cargo compiles, else null
//   writerLiveRuns(trees, writer)     -> [{ w, ok: true, scope, ts, id, live: true }] the writer's runs in flight; never clears a broken crate

import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { compiledScope } from '../../../scripts/broker/cargo-scope-dirs.mjs';
import { findReal } from '../../../scripts/broker/build-run.mjs';
import { commandCwd } from '../../lib/shell-cwd.mjs';
import { sameWriterId } from '../../lib/tool-writes.mjs';
import { cargoCompiles, exitCoversEveryCompile } from '../../lib/crate-checks.mjs';

const ENDED = 'ended';
const LIVE = 'running';
const LIVE_LIMITS = 2;
const MS_PER_SECOND = 1000;
const RUNS_REL = join('target', 'broker', 'runs');
const RUN_FILE = /^run-.+\.json$/;
const RUNS_NEWEST = 80;

export function scopeOf(args, cwd) {
  try {
    return compiledScope(args, cwd, findReal('cargo') || 'cargo').scope.filter((s) => !s.startsWith('!'));
  } catch {
    return [cwd];
  }
}

function compileCredit(record, { pipefail }) {
  if (!exitCoversEveryCompile(record.command, { pipefail })) return null;
  const compiles = cargoCompiles(record.command);
  if (!compiles.length) return null;
  const scope = [...new Set(compiles.flatMap(({ args, at }) => scopeOf(args, commandCwd(record.command, record.cwd, { upto: at }))))];
  return { scope, ts: Date.parse(record.startedAt) };
}

export function runCredit(record) {
  if (!record || record.status !== ENDED || record.exit !== 0) return null;
  return compileCredit(record, { pipefail: record.pipefail === true });
}

/**
 * The compiles of a run still going (KIT-T2067): its end is not known, so it vouches for nothing yet, but a writer that stops with
 * its check in flight is not told it ran none. A record past twice its limit (the run time and an equal wait in the build queue)
 * is a worker that died and counts for nothing. The run's shell sets pipefail, so a pipe joins like `&&`.
 */
export function liveRunCredit(record, now = Date.now()) {
  if (!record || record.status !== LIVE) return null;
  const startedAt = Date.parse(record.startedAt);
  if (!Number.isFinite(startedAt) || now - startedAt > record.limitS * MS_PER_SECOND * LIVE_LIMITS) return null;
  return compileCredit(record, { pipefail: true });
}

const readRecord = (file) => { try { return JSON.parse(readFileSync(file, 'utf8')); } catch { return null; } };

function writerRuns(trees, writer) {
  return trees.flatMap((tree) => {
    const dir = join(tree, RUNS_REL);
    let names = [];
    try { names = readdirSync(dir).filter((n) => RUN_FILE.test(n)).sort().slice(-RUNS_NEWEST); } catch { /* no runs folder */ }
    return names.map((n) => readRecord(join(dir, n))).filter((r) => r && r.writer && sameWriterId(r.writer, writer));
  });
}

export function writerRunCredits(trees, writer) {
  return writerRuns(trees, writer).flatMap((r) => {
    const credit = runCredit(r);
    return credit ? [{ w: writer, ok: true, scope: credit.scope, ts: credit.ts, id: r.id }] : [];
  });
}

export function writerLiveRuns(trees, writer, now = Date.now()) {
  return writerRuns(trees, writer).flatMap((r) => {
    const credit = liveRunCredit(r, now);
    return credit ? [{ w: writer, ok: true, scope: credit.scope, ts: credit.ts, id: r.id, live: true }] : [];
  });
}
