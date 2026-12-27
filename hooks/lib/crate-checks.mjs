// crate-checks.mjs — what each writer's cargo check/build/clippy said about the crates it edits (KIT-T1211). Several writers
// share one checkout; a shared crate left not compiling between tool rounds blocks every other writer and the maintainer's
// demo. Two uses: a failed check names the live writer whose uncommitted edit holds the failing file, and a subagent that ends
// with an edited crate its own last check did not cover, or covered and failed, is told once.
//
//   crateCheckArgs(command)                    -> ['check', '-p', 'x'] for a `cargo check|build|clippy` line, or null
//   outcomeOf(output)                          -> { failed }  from cargo's text: an `error` line, `could not compile`
//   errorFiles(output, cwd)                    -> absolute paths of the files named by the first `--> path:line:col` line of each
//                                                 error diagnostic (never a warning's or a note's) or, in the short format, `path:line:col: error` lines
//   recordCheck(root, { writer, ok, scope, failed?, unfinished?, ts }) / readChecks(root)   the append-only record of checks:
//     written under the outermost superproject of `root`, read from every root that can hold one (check-roots.mjs, KIT-T1722)
//   wasKilled(output)                          -> true when the output shows a process ended by a signal or a timeout (exit 124/137/143)
//   wasLinkLocked(output)                      -> true when the linker could not open its output file another process holds (LNK1104)
//   culprits({ files, writer, claimants })     -> [{ file, claimant }] other live writers claiming a failing file
//   cargoCompiles(command)                     -> [{ args, compileOnly, at }] each `cargo check|build|clippy|test` of the line, past
//                                                 wrappers (`timeout 165`); a test run is a check of its packages that fails only on a
//                                                 compile error; `at` is its segment index
//   cargoCompile(command)                      -> the first of those, or null
//   exitCoversEveryCompile(command)            -> true when the command's exit speaks for each compile in it (`&&` joins only)
//   unverifiedCrates({ trees, writer, checks, notAfter?, since? }) -> [{ crate, failed }] crates the writer edited after, or that
//     failed in, its last covering check; a check covers a crate when the crate directory is inside its recorded scope; an edit
//     newer than `notAfter` or older than `since` (ms) is not counted, nor is an edit of a file no uncommitted change holds
//     (a commit landed it)
//   crateDirOf(file)                           -> nearest directory holding a Cargo.toml, or ''
//   nudgeText(unverified)                      -> the stop message naming each crate

import { existsSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { appendTurnRecord, readTurnRecords } from './turn-state.mjs';
import { gitTry } from './exec.mjs';
import { segments } from './shell-segments.mjs';
import { inScope } from '../../scripts/broker/cargo-scope-dirs.mjs';
import { sameWriterId, writerId } from './tool-writes.mjs';
import { commandWordIndex } from './command-lead.mjs';
import { checkTrees, outermostRoot } from './check-roots.mjs';

const SLOT = 'cratechecks';
const CHECK_VERB = /^(?:check|c|clippy|build|b)$/;
const TEST_VERB = /^(?:test|t)$/;
const CHECK_ARG = 'check';
const NO_RUN = '--no-run';
const FAILED = /\berror(?:\[E\d+\])?:|could not compile|aborting due to/;
const COMPILE_FAILED = /\berror\[E\d+\]:|could not compile|aborting due to/;
const DIAGNOSTIC_HEADER = /^\s*(error|warning)(?:\[[A-Z]\d+\])?:/i;
const DIAGNOSTIC_NOTE = /^\s*(?:note|help):/;
const ARROW_SITE = /^\s*-->\s+(\S+?):\d+:\d+/;
const SHORT_ERROR_SITE = /^(\S+?):\d+:\d+:\s+error/;
const REDIRECT = /^\d*>/;
const RECORDS_MAX = 400;
const LEADING = /^(?:[A-Za-z_][A-Za-z0-9_]*=\S*\s+)*/;

/**
 * Every compile a cargo line did, in order: { args, compileOnly, at } for check, build, clippy (any error fails it) and test
 * (only a compile error fails it: a failing test compiled), `at` its segment index (for its directory after a `cd`). The cargo
 * word is found past env assignments and wrappers (`timeout 165 cargo check`, KIT-T1663).
 */
export function cargoCompiles(command) {
  const found = [];
  for (const [at, { text }] of [...segments(String(command || ''), { shell: '' })].entries()) {
    const all = text.trim().replace(LEADING, '').split(/\s+/);
    const words = all.slice(Math.max(commandWordIndex(all), 0));
    const cargo = /(?:^|[\\/])cargo(?:\.exe)?$/i.test(words[0] || '');
    const verb = words.slice(1).find((w) => !w.startsWith('+'));
    const compileOnly = TEST_VERB.test(verb || '');
    if (!cargo || !(CHECK_VERB.test(verb || '') || compileOnly)) continue;
    const args = words.slice(words.indexOf(verb)).filter((w) => !REDIRECT.test(w));
    const cargoArgs = args.includes('--') ? args.slice(0, args.indexOf('--')) : args;
    found.push({ args: compileOnly ? [CHECK_ARG, ...cargoArgs.slice(1).filter((w) => w !== NO_RUN)] : args, compileOnly, at });
  }
  return found;
}

/**
 * Whether a command's exit status speaks for every compile in it: one segment, or segments joined by `&&` alone. A pipe
 * (`cargo check | tail`) or a `;` hands the exit to a later program, so an exit of 0 there proves nothing (KIT-T1663).
 * `pipefail` (a broker run's shell sets it, KIT-T1771) lets a pipe join too: its exit is the first failing stage's.
 */
export function exitCoversEveryCompile(command, { pipefail = false } = {}) {
  const parts = segments(String(command || ''), { shell: '' });
  const joins = pipefail ? ['&&', '|'] : ['&&'];
  return !parts.ambiguous && parts.every((s, i) => i === 0 || joins.includes(s.after));
}

/** The first compile of a cargo line ({ args, compileOnly, at }), or null. */
export const cargoCompile = (command) => cargoCompiles(command)[0] ?? null;

export const crateCheckArgs = (command) => cargoCompile(command)?.args ?? null;

export const outcomeOf = (output, { compileOnly = false } = {}) => ({ failed: (compileOnly ? COMPILE_FAILED : FAILED).test(String(output || '')) });

// The first `--> path:line:col` of each error diagnostic: a warning's site names no failure (KIT-T1672), nor does one under an
// error's notes, which may point into a crate that compiles. The short message format names its kind on the site line itself.
function errorSites(output) {
  const sites = [];
  let kind = '';
  for (const line of String(output || '').split(/\r?\n/)) {
    const header = DIAGNOSTIC_HEADER.exec(line);
    if (header) kind = header[1].toLowerCase();
    else if (DIAGNOSTIC_NOTE.test(line)) kind = '';
    const arrow = kind === 'error' ? ARROW_SITE.exec(line) : null;
    if (arrow) { sites.push(arrow[1]); kind = ''; }
    const short = SHORT_ERROR_SITE.exec(line);
    if (short) sites.push(short[1]);
  }
  return sites;
}

export function errorFiles(output, cwd) {
  const found = new Set();
  for (const rel of errorSites(output)) {
    for (let dir = resolve(cwd); ; dir = dirname(dir)) {
      if (existsSync(resolve(dir, rel))) { found.add(resolve(dir, rel)); break; }
      if (dirname(dir) === dir) break;
    }
  }
  return [...found];
}

/**
 * `failed`: on a failed check, the crate directories its diagnostics name (slash, lower case); the check fails only those.
 * `unfinished`: the check was killed or timed out, or its compiler died: it credits nothing and condemns no other crate.
 */
export const recordCheck = (root, { writer, ok, scope, failed, unfinished = false, ts = Date.now() }) => appendTurnRecord(outermostRoot(root), SLOT,
  { w: writer, ts, ok, scope, ...(failed ? { failed: failed.map(slash) } : {}), ...(unfinished ? { unfinished: true } : {}) });

// A cargo or compiler process ended by a signal or a timeout: exit 124 (timeout), 137 (SIGKILL), 143 (SIGTERM), a reported
// signal, or Windows' console-interrupt status. Writers print the exit as `exit=$?`.
const KILLED = /\((?:exit (?:code|status)): (?:124|137|143|0xc000013a)\)|\bexit=(?:124|137|143)\b|\(signal: (?:9|15)\b|\bSIG(?:TERM|KILL)\b/i;
export const wasKilled = (output) => KILLED.test(String(output || ''));

// The linker could not write its output because another process holds the file (a test exe still running): no fault of the
// code, so it counts like a killed check (KIT-T1675).
const LINK_LOCK = /\bLNK1104\b|cannot open file|being used by another process|os error 32\b/i;
export const wasLinkLocked = (output) => LINK_LOCK.test(String(output || ''));
export const readChecks = (root) => checkTrees(root).flatMap((tree) => readTurnRecords(tree, SLOT)).sort((a, b) => a.ts - b.ts).slice(-RECORDS_MAX);

const slash = (p) => String(p).replace(/\\/g, '/').toLowerCase();

export function culprits({ files, writer, claimants, relOf }) {
  return files.flatMap((file) => claimants
    .filter((c) => !sameWriterId(writerId(c.session, c.agent), writer) && relOf(c.tree, file) in (c.claims || {}))
    .map((claimant) => ({ file, claimant })));
}

export function crateDirOf(file) {
  for (let dir = dirname(file); ; dir = dirname(dir)) {
    if (existsSync(join(dir, 'Cargo.toml'))) return dir;
    if (dirname(dir) === dir) return '';
  }
}

const STATUS_PATH_AT = 3;

// The files of `tree` with changes no commit holds yet (tracked changes and untracked files), as lower-case slash paths; null when git cannot say.
export function uncommittedFiles(tree) {
  const status = gitTry(['-c', 'core.quotepath=off', 'status', '--porcelain', '-uall'], tree);
  if (!status.ok) return null;
  return new Set(status.out.split('\n').filter(Boolean).map((l) => slash(l.slice(STATUS_PATH_AT).split(' -> ').pop().replace(/^"|"$/g, ''))));
}

export function unverifiedCrates({ trees, writer, checks, notAfter = Infinity, since = 0 }) {
  const lastEdit = new Map();
  for (const tree of trees) {
    const dirty = uncommittedFiles(tree);
    for (const e of readTurnRecords(tree, 'toolwrites')) {
      if (e.w !== writer || !/\.rs$/i.test(e.p || '') || (e.ts || 0) > notAfter || (e.ts || 0) < since) continue;
      if (dirty && !dirty.has(slash(e.p))) continue;
      const crate = crateDirOf(join(tree, e.p));
      if (crate) lastEdit.set(crate, Math.max(lastEdit.get(crate) || 0, e.ts || 0));
    }
  }
  const mine = checks.filter((c) => c.w === writer);
  return [...lastEdit].flatMap(([crate, editedAt]) => {
    const covering = mine.filter((c) => (c.scope || []).length && inScope(join(crate, 'src', 'lib.rs'), c.scope)).sort((a, b) => b.ts - a.ts)[0];
    if (!covering || covering.ts < editedAt) return [{ crate: slash(crate), failed: false }];
    if (covering.ok) return [];
    // A failed check that names the crates it failed in (KIT-T1672) fails only those; another crate it covered is unverified, and
    // a check that did not finish (killed, timed out, a compiler that died) condemns none.
    const failedHere = !Array.isArray(covering.failed) || covering.failed.includes(slash(crate));
    return [{ crate: slash(crate), failed: failedHere, unfinished: !failedHere && covering.unfinished === true }];
  });
}

export function nudgeText(unverified) {
  return [
    'You edited Rust crates whose last check you cannot vouch for, and other writers share them (KIT-T1211):',
    ...unverified.map((u) => `  ${u.crate}: ${u.failed ? 'your last cargo check of it FAILED' : u.unfinished ? 'your last cargo check of it did not finish (killed, timed out or its compiler died): run it again' : 'no cargo check after your last edit of it'}`),
    'Run `cargo check -p <crate>` for each (a foreground call), fix what it reports, then finish. A crate left not compiling blocks every other writer and the maintainer\'s demo.',
  ].join('\n');
}
