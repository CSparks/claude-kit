// run-credits.mjs — what a finished broker run (`builds --run`, scripts/broker/detached-run.mjs) proves about the crates it
// compiled (KIT-T1663, KIT-T1924). The run's record, not its output, says what ran and how it ended; a record with
// `pipefail: true` (the worker confirmed `set -o pipefail` applied) lets an exit of 0 speak for every stage of a pipeline too.
//
//   runCredit(record)                 -> { scope, ts } when the run ended green over every cargo compile in its command, else null;
//                                        ts is when the run started: an edit made after it began stays unverified
//   writerRunCredits(trees, writer)   -> [{ w, ok: true, scope, ts, id }] the credits of every run the writer started under `trees`

import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { compiledScope } from '../../scripts/broker/cargo-scope-dirs.mjs';
import { findReal } from '../../scripts/broker/build-run.mjs';
import { commandCwd } from './shell-cwd.mjs';
import { sameWriterId } from './tool-writes.mjs';
import { cargoCompiles, exitCoversEveryCompile } from './crate-checks.mjs';

const ENDED = 'ended';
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

export function runCredit(record) {
  if (!record || record.status !== ENDED || record.exit !== 0 || !exitCoversEveryCompile(record.command, { pipefail: record.pipefail === true })) return null;
  const compiles = cargoCompiles(record.command);
  if (!compiles.length) return null;
  const scope = [...new Set(compiles.flatMap(({ args, at }) => scopeOf(args, commandCwd(record.command, record.cwd, { upto: at }))))];
  return { scope, ts: Date.parse(record.startedAt) };
}

const readRecord = (file) => { try { return JSON.parse(readFileSync(file, 'utf8')); } catch { return null; } };

export function writerRunCredits(trees, writer) {
  return trees.flatMap((tree) => {
    const dir = join(tree, RUNS_REL);
    let names = [];
    try { names = readdirSync(dir).filter((n) => RUN_FILE.test(n)).sort().slice(-RUNS_NEWEST); } catch { /* no runs folder */ }
    return names.map((n) => readRecord(join(dir, n))).filter((r) => r && r.writer && sameWriterId(r.writer, writer)).flatMap((r) => {
      const credit = runCredit(r);
      return credit ? [{ w: writer, ok: true, scope: credit.scope, ts: credit.ts, id: r.id }] : [];
    });
  });
}
