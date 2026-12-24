// Hook-side checks for the doc tree (KIT-T284; the tree itself is scripts/doc-tree.mjs).
// A repo is covered once docs/TREE.md exists. Every check is a pure decision — the hooks own
// exit codes and exclusions (check-id `doc-tree`).
//
//   newUnitMissingHeader(file, isExcluded)         pre-write: new crate/concern folder, no header
//   structuralPaths / docTreeCommitViolation       commit-gate: structure moved, tree not updated
//   orphanCommitViolation                          commit-gate: a doc the commit adds, changes or unlinks has no parent
//   surfaceCommitViolation / crateIndexViolation   commit-gate: a crate's public surface changed, docs did not

import { existsSync, readFileSync, realpathSync } from 'node:fs';
import { spawnSync } from 'node:child_process';
import { join, relative, basename, dirname, resolve } from 'node:path';
import { gitRoot } from './paths.mjs';
import { isTrustedScriptRoot } from './registry.mjs';
import { walkTree, isSource, MANIFESTS, SKIP_DIRS } from '../../scripts/tree-walk.mjs';
import { adoptedDocTree, buildIndex, unitKind, orphanDocs, docLinkTargets, HEADER, INDEX_REL, HEADER_MAX_LINES } from '../../scripts/doc-tree.mjs';

const SHOWN = 6;
const norm = (p) => p.replace(/\\/g, '/');

// realpath of the nearest existing ancestor + the not-yet-created remainder, so a path under a
// directory the write is about to create still compares equal to its git root.
function canonical(p) {
  const rest = [];
  let cur = resolve(p);
  while (!existsSync(cur) && dirname(cur) !== cur) { rest.unshift(basename(cur)); cur = dirname(cur); }
  try { cur = realpathSync.native(cur); } catch { /* keep the resolved form */ }
  return join(cur, ...rest);
}

/**
 * Block message when writing `file` creates a new crate/concern folder with no header doc.
 * `isExcluded(root, absFile)` applies the project's `doc-tree` path exclusions.
 * `exists` says whether the file was there before the write (default: it is on disk now).
 */
export function newUnitMissingHeader(file, isExcluded = () => false, { exists } = {}) {
  const abs = canonical(file);
  let existing = dirname(abs);
  while (!existsSync(existing) && dirname(existing) !== existing) existing = dirname(existing);
  const top = gitRoot(existing);
  if (!top) return null;
  const root = canonical(top);
  if (!adoptedDocTree(root) || isExcluded(root, abs)) return null;
  const rel = norm(relative(root, abs));
  const present = existsSync(abs);
  if (rel.startsWith('..') || (exists ?? present)) return null;
  const name = basename(rel);
  if (!MANIFESTS.has(name) && !isSource(name)) return null;
  const dir = norm(dirname(rel)) === '.' ? '' : norm(dirname(rel));
  if (dir.split('/').some((s) => s.startsWith('.') || SKIP_DIRS.has(s))) return null;
  const tree = walkTree(root);
  // A new file already on disk is judged as if the folder did not hold it yet.
  const landed = present ? tree.get(dir) : null;
  if (landed) landed.files = landed.files.filter((f) => f !== name);
  if (unitKind(tree, dir)) return null; // already a unit — an existing gap, not a new folder
  const parts = dir ? dir.split('/') : [];
  for (let i = 0; i <= parts.length; i++) {
    const p = parts.slice(0, i).join('/');
    if (!tree.has(p)) tree.set(p, { files: [], dirs: [] });
  }
  tree.get(dir).files.push(name);
  const kind = unitKind(tree, dir);
  if (!kind || existsSync(join(root, dir, HEADER))) return null;
  return `new ${kind} folder \`${dir || '.'}\` has no header doc.\n` +
    `Write ${join(dir, HEADER).replace(/\\/g, '/')} FIRST: what the ${kind} is and where to go next (at most ${HEADER_MAX_LINES} lines),\n` +
    `then regenerate the index: node scripts/doc-tree.mjs index --write`;
}

/**
 * Source/manifest paths added, deleted or renamed by the commit. `staged` mode judges the index
 * only; any other mode also counts unstaged and untracked changes (the strict direction).
 */
export function structuralPaths(root, mode, git) {
  const found = new Set();
  const read = (args) => (git(['-C', root, ...args]) || '').split('\n').filter(Boolean);
  const rows = read(['diff', '--cached', '--name-status', '-M']);
  if (mode !== 'staged') rows.push(...read(['diff', '--name-status', '-M', 'HEAD']));
  for (const row of rows) {
    const [status, a, b] = row.split('\t');
    if (status[0] === 'A' || status[0] === 'D') found.add(norm(a));
    else if (status[0] === 'R') { found.add(norm(a)); found.add(norm(b)); }
  }
  if (mode !== 'staged') for (const f of read(['ls-files', '--others', '--exclude-standard'])) found.add(norm(f));
  return [...found].filter((f) => isSource(basename(f)) || MANIFESTS.has(basename(f)));
}

const joinRel = (dir, name) => (dir ? `${dir}/${name}` : name);
const readDisk = (root, rel) => { try { return readFileSync(join(root, rel), 'utf8'); } catch { return ''; } };

/**
 * Block message when the commit adds, changes or renames a doc no parent doc links to, or edits a
 * parent so a child loses its last link. Orphans the commit does not touch are left to `lint`.
 */
export function orphanCommitViolation(root, changed, git, isExcluded = () => false) {
  const docs = changed.map(norm).filter((f) => f.endsWith('.md'));
  if (!adoptedDocTree(root) || !docs.length) return null;
  const orphans = new Set(orphanDocs(root));
  const found = new Map();
  for (const f of docs) if (orphans.has(f)) found.set(f, 'no parent doc links to it');
  for (const parent of docs) {
    const before = new Set(docLinkTargets(parent, git(['-C', root, 'show', `HEAD:${parent}`]) || ''));
    const after = new Set(docLinkTargets(parent, readDisk(root, parent)));
    for (const child of before) if (!after.has(child) && orphans.has(child) && !found.has(child)) found.set(child, `${parent} no longer links to it`);
  }
  const rows = [...found].filter(([f]) => !isExcluded(f));
  if (!rows.length) return null;
  return [
    `this commit leaves ${rows.length} doc(s) orphaned in the doc tree:`,
    ...rows.slice(0, SHOWN).map(([f, why]) => `  ${f} — ${why}`),
    ...(rows.length > SHOWN ? [`  +${rows.length - SHOWN} more`] : []),
    `Link each from its crate/concern header doc (${HEADER}) or a doc that header reaches, then regenerate the index:`,
    `  node scripts/doc-tree.mjs index --write`,
  ].join('\n');
}

const ITEM_KINDS = 'fn|struct|enum|trait|type|const|static|mod|union|macro';
const PUB_ITEM = new RegExp(`^[ \\t]*pub\\s+(?:(?:unsafe|async|const|extern(?:\\s+"[^"]*")?)\\s+)*(?:${ITEM_KINDS})\\b[^{;=]*`, 'gm');
const FUNCTIONAL_ITEM = new RegExp(`^[ \\t]*pub\\s+(?:(?:unsafe|async|const|extern(?:\\s+"[^"]*")?)\\s+)*(?:fn|struct|enum|trait|union)\\b[^{;=]*`, 'gm');
const IMPL_HEADER = /^[ \t]*(?:unsafe\s+)?impl\b[^{;]*/gm;
const PUB_USE = /^[ \t]*pub\s+use\b[^;]*;/gm;
const PUB_FIELD = new RegExp(`\\bpub\\s+(?!(?:${ITEM_KINDS}|use|unsafe|async|extern)\\b)[A-Za-z_]\\w*\\s*:[^,;{}=\\n]*`, 'g');
const CFG_TEST = '#[cfg(test)]';
const CRATES_SCRIPT = 'scripts/crates-md.mjs';
const CRATES_REL = 'docs/CRATES.md';
const CHOICES_REL = 'docs/CHOICES.toml';
const CRATES_CHECK_TIMEOUT_MS = 60_000;
const CRATES_OUTPUT_LINES = 8;

// The declarations of `patterns` in the code of Rust source (comments and the test module cut), normalised and sorted, one per line.
function declarations(text, patterns) {
  const code = text.split(CFG_TEST)[0].replace(/^\s*\/\/.*$/gm, '');
  const decls = patterns.flatMap((re) => [...code.matchAll(re)].map((m) => m[0].replace(/\s+/g, ' ').trim()));
  return [...new Set(decls)].sort().join('\n');
}

/** The public declarations of Rust source, normalised and sorted, one per line. */
export const publicSurface = (text) => declarations(text, [PUB_ITEM, PUB_USE, PUB_FIELD]);

/** The public functions, structs, enums, traits and unions plus every impl header of Rust source, one per line. */
export const publicFunctionality = (text) => declarations(text, [FUNCTIONAL_ITEM, IMPL_HEADER]);

export function crateOf(root, rel) {
  let dir = dirname(rel);
  for (;;) {
    const here = dir === '.' ? '' : dir;
    if (existsSync(join(root, here, 'Cargo.toml'))) return here;
    if (!here) return null;
    dir = dirname(dir);
  }
}

// True when every module on the path from lib.rs down to this file is declared `pub mod`.
function inPublicModule(root, crate, srcRel) {
  if (srcRel === 'lib.rs') return true;
  const mods = srcRel.replace(/\.rs$/, '').split('/').filter((seg, i, all) => !(seg === 'mod' && i === all.length - 1));
  return mods.every((seg, i) => {
    const parent = mods.slice(0, i).join('/');
    const files = i === 0 ? ['lib.rs'] : [`${parent}.rs`, `${parent}/mod.rs`];
    const declared = new RegExp(`^[ \\t]*pub\\s+mod\\s+${seg}\\b`, 'm');
    return files.some((f) => declared.test(readDisk(root, joinRel(joinRel(crate, 'src'), f))));
  });
}

const surfaceMoved = (before, after) => publicSurface(before) !== publicSurface(after);

/** Rust files of the commit whose public declarations differ from HEAD (`moved(before, after)` says how): [{ crate, file }]. */
export function changedSurfaces(root, changed, mode, git, moved = surfaceMoved) {
  const hits = [];
  for (const file of changed.map(norm)) {
    if (!file.endsWith('.rs')) continue;
    const crate = crateOf(root, file);
    const prefix = joinRel(joinRel(crate ?? '', 'src'), '');
    if (crate === null || !file.startsWith(prefix) || !inPublicModule(root, crate, file.slice(prefix.length))) continue;
    const before = git(['-C', root, 'show', `HEAD:${file}`]) || '';
    const after = (mode === 'staged' ? git(['-C', root, 'show', `:${file}`]) : '') || readDisk(root, file);
    if (moved(before, after)) hits.push({ crate, file });
  }
  return hits;
}

/** Block message when a crate's public surface changed and neither its header doc nor an index moved. */
export function surfaceCommitViolation(root, changed, hits) {
  if (!adoptedDocTree(root) || !hits.length) return null;
  const touched = new Set(changed.map(norm));
  const indexed = touched.has(INDEX_REL) || (existsSync(join(root, CRATES_REL)) && touched.has(CRATES_REL));
  const stale = hits.filter((h) => !indexed && !touched.has(joinRel(h.crate, HEADER)));
  if (!stale.length) return null;
  return [
    `this commit changes the public surface of ${new Set(stale.map((h) => h.crate || '.')).size} crate(s) without touching its header doc or the generated index:`,
    ...stale.slice(0, SHOWN).map((h) => `  ${h.file} (header: ${joinRel(h.crate, HEADER)})`),
    ...(stale.length > SHOWN ? [`  +${stale.length - SHOWN} more`] : []),
    `Update the crate's header doc to match, then regenerate the index: node scripts/doc-tree.mjs index --write`,
  ].join('\n');
}

/**
 * Block message when the repo ships scripts/crates-md.mjs and its `--check` finds the crate index
 * stale, run when a manifest, the ledger or a crate surface changed. A script that fails to run
 * passes. Only a root the maintainer listed with `registry-set.mjs trust-scripts` may run its own script.
 */
export function crateIndexViolation(root, changed, surfaceChanged) {
  if (!existsSync(join(root, CRATES_SCRIPT)) || !existsSync(join(root, CRATES_REL)) || !isTrustedScriptRoot(root)) return null;
  const relevant = surfaceChanged || changed.map(norm).some((f) => basename(f) === 'Cargo.toml' || f === CRATES_REL || f === CHOICES_REL);
  if (!relevant) return null;
  const r = spawnSync(process.execPath, [CRATES_SCRIPT, '--check'], { cwd: root, encoding: 'utf8', timeout: CRATES_CHECK_TIMEOUT_MS, windowsHide: true });
  if (r.status !== 1 || /ENOENT|node:internal/.test(r.stderr || '')) return null;
  const out = `${r.stdout || ''}${r.stderr || ''}`.trim().split('\n').slice(0, CRATES_OUTPUT_LINES);
  return [`${CRATES_REL} fails \`node ${CRATES_SCRIPT} --check\`:`, ...out.map((l) => `  ${l}`), `Regenerate it: node ${CRATES_SCRIPT}`].join('\n');
}

/** The first doc-reflection block message for this commit, or null. */
export function docReflectionViolation(root, changed, mode, git, isExcluded = () => false) {
  const files = changed.filter((f) => !isExcluded(norm(f)));
  const hits = changedSurfaces(root, files, mode, git);
  return orphanCommitViolation(root, files, git, isExcluded)
    || surfaceCommitViolation(root, changed, hits)
    || crateIndexViolation(root, changed, hits.length > 0);
}

/** Block message when source structure changed without the doc tree moving with it. */
export function docTreeCommitViolation(root, changed, structural) {
  if (!adoptedDocTree(root) || !structural.length) return null;
  const touched = changed.some((f) => basename(f) === HEADER || norm(f) === INDEX_REL);
  const shown = structural.slice(0, SHOWN).map((f) => `  ${f}`);
  const more = structural.length > SHOWN ? [`  +${structural.length - SHOWN} more`] : [];
  if (!touched) {
    return [
      `this commit adds, moves, renames or deletes ${structural.length} source path(s) but changes no header doc or ${INDEX_REL}:`,
      ...shown, ...more,
      `Update the affected header doc(s) (README.md in the crate/concern folder) and regenerate the index:`,
      `  node scripts/doc-tree.mjs index --write`,
    ].join('\n');
  }
  try {
    if (readFileSync(join(root, INDEX_REL), 'utf8') !== buildIndex(root)) {
      return `${INDEX_REL} is stale for the current tree — regenerate and stage it:\n  node scripts/doc-tree.mjs index --write`;
    }
  } catch {
    /* an unreadable index is not a reason to wedge a commit */
  }
  return null;
}
