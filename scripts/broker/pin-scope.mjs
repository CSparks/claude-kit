// pin-scope.mjs — what a submodule pin compiles in the consumer (KIT-T618, KIT-D211). The pin delta (the files between
// the old and new gitlink) maps to the submodule's crates; the consumer's Cargo.lock says which of its own crates use
// them. Those consumer crates are compiled, and no dependent's tests run. A delta file no crate owns (a workspace
// manifest or lock) reaches every consumer crate that uses any crate of the submodule.
//
//   pinnedConsumers(cwd, pins) -> { crates: [name], note } | null   (pins: explicit pin sessions of the job; null: no
//       Cargo.lock or a delta that cannot be read, so nothing narrower than the configured check is safe)
//   scopePin(cfg, cwd, commands, pins) -> { commands, note } | null   the auto-pin gate under `land_gate: full`: the build
//       form of the verify commands over the consumer crates reached
//   changedCrates(subCwd, refs, files) -> { crates: Set, unmapped: [path] }
//   buildOnly(commands) -> the build-check form of the verify commands, [] when none builds

import { join } from 'node:path';
import { dependentsOf, readLock } from './cargo-lock.mjs';
import { git, showFiles } from './git.mjs';
import { narrowed } from './narrow-check.mjs';

const TEST_SUBS = new Set(['test', 't']);
const BUILD_SUBS = new Set(['build', 'b', 'check', 'clippy']);
const SCOPE_VALUE_FLAGS = new Set(['-p', '--package', '--test', '--bin', '--example', '--bench', '--exclude']);
const SCOPE_FLAGS = new Set(['--lib', '--bins', '--tests', '--examples', '--benches', '--doc']);
const IGNORED_DIR = /^(?:\.ai|\.claude|\.github|docs)\//;
const DOCS = /\.(?:md|txt)$/i;
const MANIFEST = /(?:^|\/)Cargo\.toml$/;
const posix = (p) => String(p).replace(/\\/g, '/');
const parentOf = (dir) => dir.split('/').slice(0, -1).join('/');

function packageName(text) {
  const pkg = text.split(/^\[/m).find((s) => s.startsWith('package]'));
  const m = pkg && pkg.match(/^\s*name\s*=\s*"([^"]+)"/m);
  return m ? m[1] : null;
}

// Every package `ref` holds, by manifest directory ('' is the root): one ls-tree and one batched read.
function packagesAt(subCwd, ref) {
  const listed = git(['ls-tree', '-r', '--name-only', '-z', ref], subCwd).out.split(String.fromCharCode(0)).filter((p) => MANIFEST.test(p));
  const byDir = new Map();
  for (const [path, text] of showFiles(subCwd, ref, listed)) {
    const name = packageName(text);
    if (name) byDir.set(parentOf(path), name);
  }
  return byDir;
}

// The nearest enclosing package of `path`, read from the first ref that holds its manifest.
function crateOf(packages, path) {
  for (let d = parentOf(posix(path)); ; d = parentOf(d)) {
    const name = packages.map((byDir) => byDir.get(d)).find(Boolean);
    if (name) return name;
    if (!d) return null;
  }
}

export function changedCrates(subCwd, refs, files) {
  const packages = refs.map((ref) => packagesAt(subCwd, ref));
  const crates = new Set();
  const unmapped = [];
  for (const raw of files) {
    const path = posix(raw);
    const crate = crateOf(packages, path);
    if (crate) crates.add(crate);
    else if (!IGNORED_DIR.test(path) && !DOCS.test(path)) unmapped.push(path);
  }
  return { crates, unmapped };
}

export function buildOnly(commands) {
  const out = [];
  for (const cmd of commands) {
    const toks = String(cmd).trim().split(/\s+/);
    const ci = toks.indexOf('cargo');
    if (ci === -1) continue;
    const sub = toks[ci + 1];
    if (BUILD_SUBS.has(sub)) { out.push(toks.join(' ')); continue; }
    if (!TEST_SUBS.has(sub)) continue;
    const sep = toks.indexOf('--');
    const head = sep === -1 ? toks : toks.slice(0, sep);
    if (!head.includes('--no-run')) head.splice(ci + 2, 0, '--no-run');
    out.push([...head, ...(sep === -1 ? [] : toks.slice(sep))].join(' '));
  }
  return out;
}

function deltaOf(cwd, pin) {
  const old = git(['rev-parse', `HEAD:${pin.path}`], cwd).out;
  if (!old) return null;
  if (old === pin.sha) return { old, files: [] };
  const diff = git(['diff', '--name-only', '-z', old, pin.sha], pin.cwd);
  return diff.code === 0 ? { old, files: diff.out.split(String.fromCharCode(0)).filter(Boolean) } : null;
}

// Names of every crate the submodule holds at `ref`.
export function submoduleCrates(subCwd, ref) {
  return new Set(packagesAt(subCwd, ref).values());
}

export function pinnedConsumers(cwd, pins) {
  const lock = readLock(join(cwd, 'Cargo.lock'));
  if (!lock) return null;
  const moved = new Set();
  const sub = new Set();
  let wide = false;
  for (const pin of pins) {
    const delta = deltaOf(cwd, pin);
    if (!delta) return null;
    const { crates, unmapped } = changedCrates(pin.cwd, [pin.sha, delta.old], delta.files);
    wide = wide || unmapped.length > 0;
    for (const c of crates) moved.add(c);
    for (const c of submoduleCrates(pin.cwd, pin.sha)) sub.add(c);
  }
  const reach = [...(wide ? new Set([...sub, ...moved]) : moved)].filter((c) => lock.has(c));
  const crates = [...dependentsOf(lock, reach)].filter((n) => lock.get(n)?.local && !sub.has(n)).sort();
  const names = [...moved].sort();
  const delta = wide ? 'pin delta changes a workspace-level file' : names.length ? `pin delta touches ${names.join(', ')}` : 'pin delta touches no crate';
  return { crates, note: `${delta}; ${crates.length ? `compile check of ${crates.join(', ')}` : 'no consumer crate uses it'}` };
}

// A build command with its own package, target and test-binary choice replaced by the named packages.
function overCrates(command, names, lock) {
  const toks = command.split(/\s+/);
  const end = toks.indexOf('--');
  const head = end === -1 ? toks : toks.slice(0, end);
  const bare = head.filter((t, i) => !SCOPE_FLAGS.has(t) && !SCOPE_VALUE_FLAGS.has(t) && !SCOPE_VALUE_FLAGS.has(head[i - 1]));
  return narrowed(bare.join(' '), names, { lock });
}

export function scopePin(cfg, cwd, commands, pins) {
  const build = buildOnly(commands);
  if (!pins.length || !build.length) return null;
  const reached = pinnedConsumers(cwd, pins);
  if (!reached) return { commands: build, note: 'no Cargo.lock or pin delta to read; whole build check' };
  if (!reached.crates.length) return { commands: [], note: reached.note };
  // A `cd <dir> &&` build runs in another workspace than the consumer crates belong to.
  const own = build.filter((c) => !c.startsWith('cd '));
  const lock = readLock(join(cwd, 'Cargo.lock'));
  return { commands: [...new Set((own.length ? own : [cfg.affected.check]).map((c) => overCrates(c, reached.crates, lock)))], note: reached.note };
}
