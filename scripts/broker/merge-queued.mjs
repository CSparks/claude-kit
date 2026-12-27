// merge-queued.mjs — one compile for the queued builds of one package (KIT-T2463). Builds of one target folder take turns, and
// several writers of one crate each recompile its library. The build whose turn it is first compiles the test files and examples
// of the queued builds that differ from it in nothing but those targets, then runs its own command as written. The others find
// their target compiled when their turn comes. Nobody else's command, output or exit code is touched.
//
//   mergeMode(env?, cfg?)             -> 'on' | 'off'   CLAUDE_KIT_BUILD_MERGE, else "merge" in the budget config, read at every build
//   mergeRequest(args, where)         -> { key, targets } a ticket carries, or null: this build never merges
//     where = { cwd, env, targetDir }. `key` holds all that decides what is compiled but the targets: folders, packages, features,
//     profile, platform, environment, and whether it is a check. A flag not named here, a wide selection, a library's unit tests
//     (another compile of the library) or a program (built without dev-dependencies) is null.
//   mergedCall(own, tickets)          -> { args, targets, names } the one cargo call for `own` and the queued ones, named by ticket,
//                                        or null when it would compile nothing that `own` does not
//   notServed(targetDir, tickets) / markServed(targetDir, names, tickets)   a queued build is compiled for once, so a broken test
//     file fails one merged call and not each
//   runMerged({ call, launch, logFile, watch }) -> 'done' | 'stopped'   runs it with its output in `logFile`. Its exit code is
//     dropped: each command reports its own target's fault. 'stopped' when a signal ended it, or `watch()` answered true.

import { createHash } from 'node:crypto';
import { mkdirSync, openSync, closeSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { readBudgetConfig } from './build-budget.mjs';
import { killTree } from './children.mjs';

export const MERGE_ENV = 'CLAUDE_KIT_BUILD_MERGE';
/** Other builds one merged call takes: the build in front waits for their links inside its caller's time limit. */
export const MERGE_MAX_BUILDS = 4;
const WATCH_MS = 1000;
const TARGETS = { '--test': 'tests', '--example': 'examples' };
const SUBS = { test: 'build', build: 'build', run: 'build', check: 'check' };
// What is compiled depends on these, so two builds must carry the same.
const SHAPING_VALUE = new Set(['-p', '--package', '-F', '--features', '--profile', '--target', '--manifest-path']);
const SHAPING = new Set(['--all-features', '--no-default-features', '--release', '-r', '--locked', '--offline', '--frozen']);
// What is compiled does not depend on these.
const FREE_VALUE = new Set(['-j', '--jobs', '--message-format', '--color', '--target-dir']);
const FREE = new Set(['--no-fail-fast', '--no-run', '--keep-going', '-q', '--quiet', '-v', '-vv', '--verbose']);
const SHAPING_ENV = /^(CARGO_|RUSTC|RUSTDOC|RUSTFLAGS$|RUSTUP_TOOLCHAIN$)/;
const FREE_ENV = /^CARGO_(BUILD_JOBS|HOME|TARGET_DIR|TERM_\w+)$/;
const TEST_PROFILE = /^\s*\[profile\.test\b/m;

export function mergeMode(env = process.env, cfg = readBudgetConfig()) {
  const named = String(env[MERGE_ENV] || '').toLowerCase();
  return named === 'off' || named === 'on' ? named : cfg.merge;
}

const readable = (file) => { try { return readFileSync(file, 'utf8'); } catch { return ''; } };

/** `cargo test` compiles with a profile of its own when a manifest above `cwd` sets one, so `cargo build` prepares nothing for it. */
function testProfileSet(cwd) {
  for (let dir = resolve(cwd); ; dir = dirname(dir)) {
    if (TEST_PROFILE.test(readable(join(dir, 'Cargo.toml')))) return true;
    if (dirname(dir) === dir) return false;
  }
}

const shapingEnv = (env) => Object.entries(env).filter(([name]) => SHAPING_ENV.test(name) && !FREE_ENV.test(name)).map(([name, value]) => `${name}=${value}`).sort();

function parse(args) {
  const [sub, ...rest] = args.map(String);
  const kind = SUBS[sub];
  if (!kind) return null;
  const targets = { tests: [], examples: [] };
  const shaping = [];
  for (let i = 0; i < rest.length && rest[i] !== '--'; i += 1) {
    const at = rest[i].startsWith('--') ? rest[i].indexOf('=') : -1;
    const flag = at < 0 ? rest[i] : rest[i].slice(0, at);
    const value = () => (at < 0 ? rest[++i] : rest[i].slice(at + 1));
    if (TARGETS[flag]) targets[TARGETS[flag]].push(value());
    else if (SHAPING_VALUE.has(flag)) shaping.push([flag === '--package' ? '-p' : flag === '-F' ? '--features' : flag, value()]);
    else if (SHAPING.has(flag)) shaping.push([flag === '-r' ? '--release' : flag]);
    else if (FREE_VALUE.has(flag)) value();
    else if (FREE.has(flag) || /^-j\d+$/.test(flag)) continue;
    // A word that is no flag is a test's name or the program's own argument.
    else if (flag.startsWith('-') || (sub !== 'test' && sub !== 'run')) return null;
  }
  const names = [...targets.tests, ...targets.examples];
  const named = (word) => Boolean(word) && !/^-|\*/.test(word);
  if (!names.length || !names.every(named) || shaping.some((pair) => pair.length > 1 && !named(pair[1]))) return null;
  return { kind, targets, shaping: shaping.map((pair) => pair.join(' ')).sort(), flags: shaping.flat() };
}

export function mergeRequest(args, { cwd, env, targetDir }) {
  const read = targetDir ? parse(args) : null;
  if (!read || testProfileSet(cwd)) return null;
  const { kind, targets, shaping, flags } = read;
  // Hashed: a ticket is a plain file, and a CARGO_ variable may hold a registry's token.
  const key = createHash('sha256').update(JSON.stringify([kind, resolve(cwd), resolve(targetDir), shaping, shapingEnv(env)])).digest('hex');
  return { key, kind, flags, targets };
}

export function mergedCall(own, tickets) {
  if (!own) return null;
  const targets = { tests: [...own.targets.tests], examples: [...own.targets.examples] };
  const adds = ({ targets: asked }) => asked.tests.some((t) => !targets.tests.includes(t)) || asked.examples.some((e) => !targets.examples.includes(e));
  const names = [];
  for (const { name, merge } of tickets) {
    if (names.length === MERGE_MAX_BUILDS) break;
    if (merge?.key !== own.key || !adds(merge)) continue;
    names.push(name);
    for (const kind of Object.keys(targets)) targets[kind] = [...new Set([...targets[kind], ...merge.targets[kind]])];
  }
  if (!names.length) return null;
  const selected = [...targets.tests.flatMap((t) => ['--test', t]), ...targets.examples.flatMap((e) => ['--example', e])];
  return { args: [own.kind, '--keep-going', ...own.flags, ...selected], targets: { lib: false, bins: [], benches: [], ...targets }, names };
}

const servedFile = (targetDir) => join(targetDir, 'broker', 'merged-builds.json');

function servedNames(targetDir) {
  try { return new Set(JSON.parse(readFileSync(servedFile(targetDir), 'utf8'))); } catch { return new Set(); }
}

export const notServed = (targetDir, tickets) => { const served = servedNames(targetDir); return tickets.filter(({ name }) => !served.has(name)); };

/** Only the build that holds the folder writes this. A name whose build left the queue is dropped. */
export function markServed(targetDir, names, tickets) {
  const served = servedNames(targetDir);
  mkdirSync(dirname(servedFile(targetDir)), { recursive: true });
  writeFileSync(servedFile(targetDir), JSON.stringify([...tickets.map(({ name }) => name).filter((name) => served.has(name)), ...names]));
}

export function runMerged({ call, launch, logFile, watch = () => false }) {
  mkdirSync(dirname(logFile), { recursive: true });
  const log = openSync(logFile, 'w');
  const child = launch(call.args, ['ignore', log, log]);
  closeSync(log);
  if (!child) return Promise.resolve('done');
  return new Promise((done) => {
    let end = 'done';
    const stop = () => { end = 'stopped'; killTree(child.pid); };
    const signals = ['SIGINT', 'SIGTERM'];
    for (const signal of signals) process.on(signal, stop);
    const watching = setInterval(() => { if (end === 'done' && watch()) stop(); }, WATCH_MS);
    const finish = () => {
      clearInterval(watching);
      for (const signal of signals) process.off(signal, stop);
      done(end);
    };
    child.on('exit', finish);
    child.on('error', finish);
  });
}
