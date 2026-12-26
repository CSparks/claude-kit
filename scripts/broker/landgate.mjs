// landgate.mjs — the landing gate (KIT-T472, KIT-D211). With `land_gate: affected` a `--land` job compiles the crates it
// touches and runs the test targets its changed paths map to (affected.mjs), or the worker's own targeted commands;
// suite-shaped commands leave the gate and run on the suite cadence (suite.mjs). No crate runs tests because it depends
// on a touched one.
//
// A job that carries its own targeted commands (--test) runs those in place of the mapped tests (the affected set only
// fills in for a job with none, or a suite-shaped one, unless `affected.mandatory` is set); the compile check of the
// touched crates runs first either way (KIT-T677). A path the map cannot place (a root manifest or lockfile) adds no
// compile check or test of its own: a change holding nothing else runs the job's commands less the suite runs. A job
// that pins a submodule also compiles the consumer crates the pin reaches (pin-scope.mjs), with no tests of theirs.
// A crate in a nested workspace (a submodule's `rust/`) is checked and tested with `cd <workspace> &&` in front.
//
// `landGate(cfg, cwd, job, files, pins?)` (the plan's Map path → { text }, text null = deleted; the job's explicit pin
//   sessions) → null (`full`: run the job's commands as given) or
//   { commands, selection: { reasons, dropped, unmapped?, pin?, notCompiled? } }; `commands` is the whole list, an empty
//   one runs nothing; `notCompiled` says no crate was placed, so the landing compiled nothing of the gate's own.
// `affected.conformance` (a command: the framework conformance test) joins a landing only when the change maps to the test
//   target it names and no other command already runs that target.
// `isSuiteShaped(cmd, suite)` → true for a suite command (modulo -j / --no-fail-fast) or an
//   unfiltered `cargo test`.

import { selectAffected, splitSpecs } from './affected.mjs';
import { jobCommands } from './job-commands.mjs';
import { checksOf, inWorkspace } from './narrow-check.mjs';
import { pinnedConsumers } from './pin-scope.mjs';

const SELECTORS = new Set(['--test', '--tests', '--lib', '--bin', '--bins', '--example', '--examples', '--doc', '--bench']);
const TAKES_VALUE = new Set(['-p', '--package', '--features', '-F', '--profile', '-j', '--jobs', '--target', '--manifest-path', '--config', '-Z', '--exclude', '--color', '--message-format', '--format']);
const TEST_SUBS = new Set(['test', 't']);
const NAMED_TARGETS = new Set(['--test', '--bin', '--example', '--bench']);
const LIBTEST_VALUE = new Set(['--test-threads', '--skip']);
const SUITE_TEST_TARGETS = 8; // a command naming this many `--test` targets is a hand-built full suite

const normalize = (cmd) => {
  const toks = String(cmd).trim().split(/\s+/);
  const out = [];
  for (let i = 0; i < toks.length; i++) {
    if (toks[i] === '-j' || toks[i] === '--jobs') { i++; continue; }
    if (toks[i] !== '--no-fail-fast') out.push(toks[i]);
  }
  return out.join(' ');
};

// A filter of at most one character, or `_`, matches nearly every test name; a named target stays one file (KIT-T2381).
function broadFilter(args) {
  if (args.some((a) => NAMED_TARGETS.has(a))) return false;
  for (let i = 0; i < args.length; i++) {
    if (TAKES_VALUE.has(args[i]) || LIBTEST_VALUE.has(args[i])) i++;
    else if (!args[i].startsWith('-') && args[i].replace(/["']/g, '').length <= 1) return true;
  }
  return false;
}

// The library tests with no name, or a run filtered only by `--skip`, are a whole suite too (KIT-T2381).
function namelessSuite(args) {
  const end = args.findIndex((a) => /[<>|;&#]/.test(a));
  const run = end === -1 ? args : args.slice(0, end);
  if (run.includes('--no-run') || run.includes('--list')) return false;
  const named = run.some((a) => NAMED_TARGETS.has(a));
  const skips = run.some((a) => a === '--skip' || a.startsWith('--skip='));
  if (!run.includes('--lib') && (named || !skips)) return false;
  return !run.some((a, i) => !a.startsWith('-') && !NAMED_TARGETS.has(run[i - 1]) && !TAKES_VALUE.has(run[i - 1]) && !LIBTEST_VALUE.has(run[i - 1]));
}

function unfilteredTest(cmd) {
  const toks = String(cmd).trim().split(/\s+/);
  const ci = toks.indexOf('cargo');
  if (ci === -1 || !TEST_SUBS.has(toks[ci + 1])) return false;
  if (broadFilter(toks.slice(ci + 2)) || namelessSuite(toks.slice(ci + 2))) return true;
  for (let i = ci + 2; i < toks.length; i++) {
    const t = toks[i];
    if (t === '--') return toks.length === i + 1 || toks.slice(i + 1).every((a) => a.startsWith('-'));
    if (SELECTORS.has(t)) return false;
    if (TAKES_VALUE.has(t)) { i++; continue; }
    if (!t.startsWith('-')) return false;
  }
  return true;
}

function enumeratedSuite(cmd) {
  const toks = String(cmd).trim().split(/\s+/);
  const ci = toks.indexOf('cargo');
  if (ci === -1 || !TEST_SUBS.has(toks[ci + 1])) return false;
  const sep = toks.indexOf('--');
  return toks.slice(ci, sep === -1 ? undefined : sep).filter((t) => t === '--test').length >= SUITE_TEST_TARGETS;
}

export function isSuiteShaped(cmd, suite) {
  const n = normalize(cmd);
  return suite.some((s) => normalize(s) === n) || unfilteredTest(cmd) || enumeratedSuite(cmd);
}

const flagValues = (cmd, ...flags) => String(cmd).trim().split(/\s+/).filter((_, i, all) => flags.includes(all[i - 1]));
const PACKAGE_FLAGS = ['-p', '--package'];

// The conformance command joins when a touched crate it names picked a test target it names, and no command runs it yet.
function withConformance(cfg, commands, sel) {
  const { conformance } = cfg.affected;
  if (!conformance) return commands;
  const packages = flagValues(conformance, ...PACKAGE_FLAGS);
  const named = (name) => !packages.length || packages.includes(name);
  const mapped = flagValues(conformance, '--test').filter((target) => [...sel.crates].some(([name, specs]) => named(name) && [...specs].some((spec) => spec.startsWith('--test ') && spec.split(' ')[1] === target)));
  const runs = (target) => commands.some((c) => flagValues(c, '--test').includes(target) && (!packages.length || flagValues(c, ...PACKAGE_FLAGS).some(named)));
  return mapped.some((target) => !runs(target)) ? [...commands, conformance] : commands;
}

// One crate's mapped tests: the plain targets in one command, and each folded binary's module filters in a command of
// its own, because a filter applies to every binary a command runs.
function crateTests(cfg, workspace, name, specs) {
  const { plain, areas } = splitSpecs(specs);
  const prefix = `${inWorkspace(workspace)}${cfg.affected.test} -p ${name}`;
  return [...(plain.length ? [`${prefix} ${plain.join(' ')}`] : []), ...[...areas].map(([area, filters]) => `${prefix} --test ${area} -- ${[...new Set(filters)].join(' ')}`)];
}

// `affected.check` over the crates the selection holds; the whole of it when a pin's consumers cannot be read.
const touchedChecks = (cfg, sel) => (sel.unread ? [cfg.affected.check] : checksOf(cfg.affected.check, sel));

/**
 * The compile checks a landing runs under `land_gate: check` (KIT-T1115): `patch_check` touched = `affected.check` over the
 * packages the patch touches (narrow-check.mjs), none for a path the map cannot place; workspace = the whole
 * `affected.check`; off = none. Never a test.
 */
export function compileChecks(cfg, sel) {
  if (cfg.patchCheck === 'off') return [];
  if (cfg.patchCheck === 'workspace') return [cfg.affected.check];
  return touchedChecks(cfg, sel);
}

// The crates of the changed files, plus the consumer crates a pin of a submodule reaches (no tests mapped for those).
function selectionOf(cwd, files, cfg, pins = []) {
  const deleted = [...files].filter(([, f]) => f.text === null).map(([p]) => p);
  const sel = { ...selectAffected(cwd, [...files.keys()], { deleted, match: cfg.affected.match }), cwd };
  if (!pins.length) return sel;
  const reached = pinnedConsumers(cwd, pins);
  if (!reached) return { ...sel, unread: true };
  for (const name of reached.crates.filter((n) => !sel.crates.has(n))) {
    sel.crates.set(name, new Set());
    sel.workspaces.set(name, '');
  }
  return { ...sel, pin: reached.note };
}

/** `check` over the crates the changed files lie in, one command per workspace; [] when no file is in a crate. */
export const placedChecks = (cwd, files, check, match) => checksOf(check, selectionOf(cwd, files, { affected: { match } }));

// What a result says about the selection: the paths nothing placed, a pin's reach, and that nothing was compiled.
function facts(sel, checks) {
  const why = sel.crates.size ? 'patch_check is off' : sel.pin ? 'no consumer crate uses the pin' : 'no changed path is in a crate';
  return {
    ...(sel.unmapped.length ? { unmapped: sel.unmapped } : {}),
    ...(sel.pin ? { pin: sel.pin } : {}),
    ...(checks.length ? {} : { notCompiled: `no compile check: ${why}` }),
  };
}

/** For a landing that reuses a green check-only run (patch.mjs): the compile checks it needs and what its result says. */
export function landCompile(cfg, cwd, files, pins = []) {
  if (cfg.landGate !== 'affected' && cfg.landGate !== 'check') return { checks: [], selection: {} };
  const sel = selectionOf(cwd, files, cfg, pins);
  const checks = cfg.landGate === 'affected' ? touchedChecks(cfg, sel) : compileChecks(cfg, sel);
  return { checks, selection: facts(sel, checks) };
}

// The job's own commands. An auto-pin's narrowed check stands in for the whole one a job may name.
function namedBy(cfg, job) {
  const given = Array.isArray(job.commands) ? job.commands : [];
  return job.autoPin ? given.filter((c) => c !== cfg.affected.check && c !== cfg.affected.fullCheck) : given;
}

// land_gate: check — the compile check, then only the commands the job names (or verify_default when the project set one;
// an auto-pin takes no verify_default).
function checkGate(cfg, job, sel) {
  const given = namedBy(cfg, job);
  const dropped = given.filter((c) => isSuiteShaped(c, cfg.suite));
  const own = (job.autoPin ? given : jobCommands(cfg, job)).filter((c) => !dropped.includes(c));
  const checks = compileChecks(cfg, sel);
  const commands = withConformance(cfg, [...new Set([...checks, ...own])], sel);
  return { commands, selection: { reasons: sel.reasons, dropped, explicit: given.length > 0, check: cfg.patchCheck, ...facts(sel, checks) } };
}

// A change the map places nowhere: the job's commands (or verify_default) less the suite runs.
function unplacedGate(cfg, job, sel) {
  const own = jobCommands(cfg, job) || [];
  const dropped = own.filter((c) => isSuiteShaped(c, cfg.suite));
  return { commands: own.filter((c) => !dropped.includes(c)), selection: { reasons: [], dropped, ...facts(sel, []) } };
}

function affectedGate(cfg, job, sel) {
  if (sel.unmapped.length && !sel.crates.size) return unplacedGate(cfg, job, sel);
  const given = namedBy(cfg, job);
  const dropped = given.filter((c) => isSuiteShaped(c, cfg.suite));
  const kept = given.filter((c) => !dropped.includes(c));
  const checks = touchedChecks(cfg, sel);
  const gate = (commands, selection) => ({ commands: withConformance(cfg, [...new Set(commands)], sel), selection: { ...selection, dropped, ...facts(sel, checks) } });
  if (kept.length && !cfg.affected.mandatory) return gate([...checks, ...kept], { reasons: [], explicit: true });
  const tests = [...sel.crates].filter(([, specs]) => specs.size).flatMap(([name, specs]) => crateTests(cfg, sel.workspaces.get(name), name, specs));
  return gate([...checks, ...tests, ...kept], { reasons: sel.reasons });
}

export function landGate(cfg, cwd, job, files, pins = []) {
  if (cfg.landGate !== 'affected' && cfg.landGate !== 'check') return null;
  const sel = selectionOf(cwd, files, cfg, pins);
  return cfg.landGate === 'check' ? checkGate(cfg, job, sel) : affectedGate(cfg, job, sel);
}
