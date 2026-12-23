// landgate.mjs — the landing gate (KIT-T472, KIT-D211). With `land_gate: affected` a `--land` job compiles the crates it
// touches and runs the test targets its changed paths map to (affected.mjs), or the worker's own targeted commands;
// suite-shaped commands leave the gate and run on the suite cadence (suite.mjs). No crate runs tests because it depends
// on a touched one.
//
// A job that carries its own targeted commands (--test) runs those in place of the mapped tests (the affected set only
// fills in for a job with none, or a suite-shaped one, unless `affected.mandatory` is set); the compile check of the
// touched crates runs first either way (KIT-T677). A path the map cannot place (a root manifest or lockfile) adds no
// compile check or test of its own: a change holding nothing else runs the job's commands less the suite runs.
// A crate in a nested workspace (a submodule's `rust/`) is checked and tested with `cd <workspace> &&` in front.
//
// `landGate(cfg, cwd, job, files)` (the plan's Map path → { text }, text null = deleted) → null (run the job's commands as given) or
//   { commands, selection: { reasons, dropped, unmapped? } }; `commands` is the whole list, an empty one runs nothing.
// `affected.conformance` (a command: the framework conformance test) joins a landing only when the change maps to the test
//   target it names and no other command already runs that target.
// `isSuiteShaped(cmd, suite)` → true for a suite command (modulo -j / --no-fail-fast) or an
//   unfiltered `cargo test`.

import { selectAffected, splitSpecs } from './affected.mjs';
import { jobCommands } from './job-commands.mjs';

const SELECTORS = new Set(['--test', '--tests', '--lib', '--bin', '--bins', '--example', '--examples', '--doc', '--bench']);
const TAKES_VALUE = new Set(['-p', '--package', '--features', '-F', '--profile', '-j', '--jobs', '--target', '--manifest-path', '--config', '-Z', '--exclude']);
const TEST_SUBS = new Set(['test', 't']);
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

function unfilteredTest(cmd) {
  const toks = String(cmd).trim().split(/\s+/);
  const ci = toks.indexOf('cargo');
  if (ci === -1 || !TEST_SUBS.has(toks[ci + 1])) return false;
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

const inWorkspace = (dir) => (dir ? `cd ${dir} && ` : '');

// One crate's mapped tests: the plain targets in one command, and each folded binary's module filters in a command of
// its own, because a filter applies to every binary a command runs.
function crateTests(cfg, workspace, name, specs) {
  const { plain, areas } = splitSpecs(specs);
  const prefix = `${inWorkspace(workspace)}${cfg.affected.test} -p ${name}`;
  return [...(plain.length ? [`${prefix} ${plain.join(' ')}`] : []), ...[...areas].map(([area, filters]) => `${prefix} --test ${area} -- ${[...new Set(filters)].join(' ')}`)];
}

const WORKSPACE_FLAGS = new Set(['--workspace', '--all']);
const FEATURE_FLAGS = new Set(['--features', '-F']);
const withoutFeatures = (tokens) => tokens.filter((t, i) => !FEATURE_FLAGS.has(t) && !FEATURE_FLAGS.has(tokens[i - 1]));

// cargo refuses a `package/feature` whose package the command does not select, so only the selected packages' stay.
function selectedFeatures(tokens, names) {
  const out = [];
  for (let i = 0; i < tokens.length; i++) {
    if (!FEATURE_FLAGS.has(tokens[i])) { out.push(tokens[i]); continue; }
    const kept = String(tokens[i + 1]).split(',').filter((f) => !f.includes('/') || names.includes(f.split('/')[0]));
    if (kept.length) out.push(tokens[i], kept.join(','));
    i++;
  }
  return out;
}

// `affected.check` narrowed to `names`: --workspace becomes one -p per package; a command with none gets them at the end.
function narrowed(check, names, nested) {
  const tokens = String(check).trim().split(/\s+/);
  const scope = names.flatMap((n) => ['-p', n]);
  const at = tokens.findIndex((t) => WORKSPACE_FLAGS.has(t));
  const out = at === -1 ? [...tokens, ...scope] : [...tokens.slice(0, at), ...scope, ...tokens.slice(at + 1).filter((t) => !WORKSPACE_FLAGS.has(t))];
  return (nested ? withoutFeatures(out) : selectedFeatures(out, names)).join(' ');
}

// `affected.check` over the crates the selection placed, one command per workspace.
function touchedChecks(cfg, sel) {
  const byWorkspace = new Map();
  for (const name of sel.crates.keys()) {
    const ws = sel.workspaces.get(name) || '';
    byWorkspace.set(ws, [...(byWorkspace.get(ws) || []), name]);
  }
  return [...byWorkspace].map(([ws, names]) => `${inWorkspace(ws)}${narrowed(cfg.affected.check, names, !!ws)}`);
}

/**
 * The compile checks a landing runs under `land_gate: check` (KIT-T1115): `patch_check` touched = `affected.check` over the
 * packages the patch touches, one command per workspace (a nested workspace drops the superproject's --features); workspace, or a
 * path the map cannot place = the whole `affected.check`; off = none. Never a test.
 */
export function compileChecks(cfg, sel) {
  if (cfg.patchCheck === 'off') return [];
  if (cfg.patchCheck === 'workspace' || sel.unmapped.length) return [cfg.affected.check];
  return touchedChecks(cfg, sel);
}

const selectionOf = (cwd, files, cfg) => selectAffected(cwd, [...files.keys()], { deleted: [...files].filter(([, f]) => f.text === null).map(([p]) => p), match: cfg.affected.match });

/** The compile checks a landing of `files` needs (patch.mjs: a landing that reuses a green check-only run); none under `full`. */
export function landChecks(cfg, cwd, files) {
  if (cfg.landGate === 'affected') return touchedChecks(cfg, selectionOf(cwd, files, cfg));
  return cfg.landGate === 'check' ? compileChecks(cfg, selectionOf(cwd, files, cfg)) : [];
}

// land_gate: check — the compile check, then only the commands the job names (or verify_default when the project set one).
function checkGate(cfg, job, sel) {
  const given = Array.isArray(job.commands) && job.commands.length ? job.commands : [];
  const dropped = given.filter((c) => isSuiteShaped(c, cfg.suite));
  const own = jobCommands(cfg, job).filter((c) => !dropped.includes(c));
  const commands = withConformance(cfg, [...new Set([...compileChecks(cfg, sel), ...own])], sel);
  return { commands, selection: { reasons: sel.reasons, dropped, explicit: given.length > 0, check: cfg.patchCheck } };
}

// A change the map places nowhere: the job's commands (or verify_default) less the suite runs; null when none leaves.
function unplacedGate(cfg, job, sel) {
  const own = jobCommands(cfg, job) || [];
  const dropped = own.filter((c) => isSuiteShaped(c, cfg.suite));
  if (!dropped.length) return null;
  return { commands: own.filter((c) => !dropped.includes(c)), selection: { reasons: [], dropped, unmapped: sel.unmapped } };
}

function affectedGate(cfg, job, sel) {
  if (sel.unmapped.length && !sel.crates.size) return unplacedGate(cfg, job, sel);
  const given = Array.isArray(job.commands) && job.commands.length ? job.commands : [];
  const dropped = given.filter((c) => isSuiteShaped(c, cfg.suite));
  const kept = given.filter((c) => !dropped.includes(c));
  const unplaced = sel.unmapped.length ? { unmapped: sel.unmapped } : {};
  const gate = (commands, selection) => ({ commands: withConformance(cfg, [...new Set(commands)], sel), selection: { ...selection, dropped, ...unplaced } });
  const checks = touchedChecks(cfg, sel);
  if (kept.length && !cfg.affected.mandatory) return gate([...checks, ...kept], { reasons: [], explicit: true });
  const tests = [...sel.crates].filter(([, specs]) => specs.size).flatMap(([name, specs]) => crateTests(cfg, sel.workspaces.get(name), name, specs));
  return gate([...checks, ...tests, ...kept], { reasons: sel.reasons });
}

export function landGate(cfg, cwd, job, files) {
  if (cfg.landGate !== 'affected' && cfg.landGate !== 'check') return null;
  const sel = selectionOf(cwd, files, cfg);
  return cfg.landGate === 'check' ? checkGate(cfg, job, sel) : affectedGate(cfg, job, sel);
}
