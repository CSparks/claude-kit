// code-index-source.mjs — which files the code index covers and what changed since it last
// looked (KIT-T289). Git is the change signal: one `git status` per root (git keeps its own stat
// cache) plus the HEAD it was taken at, so a warm call never walks the tree. A root that is not
// a git repo falls back to the full walk. Paths are root-relative with the framework prefix.

import { closeSync, existsSync, openSync, readdirSync, readSync, statSync } from 'node:fs';
import { execFile, spawnSync } from 'node:child_process';
import { join } from 'node:path';
import { SKIP_DIRS } from './tree-walk.mjs';
import { frameworkRoots } from './q-framework.mjs';
import { classify } from './code-index-extract.mjs';

const MAX_BYTES = 1_500_000;
const GITIGNORE = '.gitignore';
const AI_STORES = ['tickets', 'decisions', 'notes', 'questions', 'inbox'];
const GIT_BUFFER = 1 << 28;
const OID_HEADER = '# branch.oid ';
const V1_PATH_AT = 8; // `1 XY sub mH mI mW hH hI <path>`
const UNMERGED_PATH_AT = 10; // `u XY sub m1 m2 m3 mW h1 h2 h3 <path>`
const AI_ITEM = /(?:^|\/)\.ai\/[^/]+\/[^/]+\.md$/;

// Build and cache folders git does not track are never indexed; a source folder under src/ sharing a name stays.
const SCRATCH = /^(?:(?!src\/)[^/]+\/)*(?:target|node_modules|dist|build|out|coverage|__pycache__|\.cache)\//;
const UNTRACKED = '? ';
const TAG_LENGTH = UNTRACKED.length;
const isScratch = (entry) => entry.startsWith(UNTRACKED) && SCRATCH.test(entry.slice(TAG_LENGTH));

/** Names the rule above, so an index built without it is re-listed whole. */
export const SOURCE_STAMP = SCRATCH.source;

/** The repo root, then each adopted framework submodule whole (every crate, whatever its folder): [{ dir, prefix }]. */
export function indexRoots(root) {
  const fw = frameworkRoots(root).map(({ dir }) => ({ dir, prefix: `${dir.slice(root.length + 1).replace(/\\/g, '/')}/` }));
  return [{ dir: root, prefix: '' }, ...fw];
}

function git(dir, args) {
  const r = spawnSync('git', ['-C', dir, ...args], { encoding: 'utf8', maxBuffer: GIT_BUFFER, windowsHide: true });
  return r.status === 0 ? r.stdout : null;
}

function parseStatus(out) {
  let head = '';
  const dirty = [];
  for (const entry of out.split('\0')) {
    if (entry.startsWith(OID_HEADER)) head = entry.slice(OID_HEADER.length);
    else if (entry.startsWith('1 ')) dirty.push(entry.split(' ').slice(V1_PATH_AT).join(' '));
    else if (entry.startsWith(UNTRACKED)) { if (!isScratch(entry)) dirty.push(entry.slice(TAG_LENGTH)); }
    else if (entry.startsWith('u ')) dirty.push(entry.split(' ').slice(UNMERGED_PATH_AT).join(' '));
  }
  return { head, dirty };
}

// Submodules are their own roots, so the superproject skips them (halves its status time).
const STATUS_ARGS = ['status', '--porcelain=v2', '--branch', '-uall', '-z', '--no-renames', '--ignore-submodules=all'];

/** HEAD and the dirty paths (modified, staged, untracked, deleted) of one git root, or null. */
function gitState(dir) {
  return new Promise((resolve) => {
    execFile('git', ['-C', dir, ...STATUS_ARGS], { maxBuffer: GIT_BUFFER, windowsHide: true }, (err, out) => resolve(err ? null : parseStatus(out)));
  });
}

/** { [prefix]: gitState } for every root (queried in parallel), or null when any is not a git repo. */
export async function gitStates(roots) {
  const states = await Promise.all(roots.map((r) => gitState(r.dir)));
  if (states.some((s) => !s)) return null;
  return Object.fromEntries(roots.map((r, i) => [r.prefix, states[i]]));
}

/** Paths to re-check since `prev` (a gitStates result); null means re-list everything (also when a root is new). */
export function changedPaths(roots, prev, cur) {
  const set = new Set();
  for (const r of roots) {
    const before = prev[r.prefix];
    if (!before) return null; // a root the index has never seen: list it whole
    const now = cur[r.prefix];
    for (const p of [...before.dirty, ...now.dirty]) set.add(r.prefix + p);
    // An ignore file that turned dirty, turned clean or moved with HEAD can hide whole trees git then never reports:
    // list the roots whole so their rows go. One that stays dirty across refreshes does not re-list every call.
    const ignoreFlip = (p) => isIgnoreFile(p) && before.dirty.includes(p) !== now.dirty.includes(p);
    if ([...before.dirty, ...now.dirty].some(ignoreFlip)) return null;
    if (before.head && before.head !== now.head) {
      const diff = git(r.dir, ['diff', '--name-only', '-z', '--no-renames', before.head, now.head]);
      if (diff === null) return null;
      const moved = diff.split('\0').filter(Boolean);
      if (moved.some(isIgnoreFile)) return null;
      for (const p of moved) set.add(r.prefix + p);
    }
  }
  return set;
}

const isIgnoreFile = (p) => p.split('/').pop() === GITIGNORE;

/** One record for `rel`, or null when it is not (or no longer) indexable. */
export function describe(root, rel) {
  const cls = AI_ITEM.test(rel) ? { kind: 'ticket', lang: 'md' } : classify(rel);
  if (!cls) return null;
  const abs = join(root, rel);
  let st;
  try { st = statSync(abs); } catch { return null; }
  if (!st.isFile() || st.size > MAX_BYTES) return null;
  return { rel, abs, size: st.size, mtimeMs: st.mtimeMs, ...cls };
}

function* walk(abs, rel) {
  let entries;
  try { entries = readdirSync(abs, { withFileTypes: true }); } catch { return; }
  for (const e of entries) {
    const childRel = rel ? `${rel}/${e.name}` : e.name;
    const childAbs = join(abs, e.name);
    if (e.isFile()) { yield childRel; continue; }
    if (!e.isDirectory() || e.isSymbolicLink() || e.name.startsWith('.') || SKIP_DIRS.has(e.name)) continue;
    if (existsSync(join(childAbs, '.git'))) continue; // another repo: indexed only as an adopted framework
    yield* walk(childAbs, childRel);
  }
}

/** Work-store items of one root, read directly (the `.ai` dir may be a junction). */
export function aiPaths(dir, prefix) {
  const out = [];
  for (const store of AI_STORES) {
    let names;
    try { names = readdirSync(join(dir, '.ai', store)); } catch { continue; }
    for (const n of names) if (n.endsWith('.md')) out.push(`${prefix}.ai/${store}/${n}`);
  }
  return out;
}

/** The top-level `.ai/` configs and SESSION.md of one root: not items, but searched. */
export function aiTopFiles(dir, prefix) {
  let entries;
  try { entries = readdirSync(join(dir, '.ai'), { withFileTypes: true }); } catch { return []; }
  return entries.filter((e) => e.isFile() && (classify(e.name)?.kind === 'config' || e.name === 'SESSION.md')).map((e) => `${prefix}.ai/${e.name}`);
}

// `ls-files -t` entries are `<tag> <path>`, the tag `?` for an untracked file.
function universeOf(r) {
  const listed = git(r.dir, ['ls-files', '-t', '-co', '--exclude-standard', '-z']);
  const code = listed === null ? [...walk(r.dir, '')] : listed.split('\0').filter((e) => e && !isScratch(e)).map((e) => e.slice(TAG_LENGTH));
  return [...code.map((p) => r.prefix + p), ...aiPaths(r.dir, r.prefix), ...aiTopFiles(r.dir, r.prefix)];
}

const PROBE_BYTES = 4096;

function isText(abs) {
  let fd;
  try {
    fd = openSync(abs, 'r');
    const buf = Buffer.alloc(PROBE_BYTES);
    return !buf.subarray(0, readSync(fd, buf, 0, PROBE_BYTES, 0)).includes(0);
  } catch {
    return false;
  } finally {
    if (fd !== undefined) closeSync(fd);
  }
}

const NO_EXTENSION = '(no extension)';
const extOf = (rel) => { const name = rel.split('/').pop(); return name.includes('.') ? `.${name.split('.').pop().toLowerCase()}` : NO_EXTENSION; };

/**
 * What the index leaves out of the repo's files on purpose, for a search with no hits to name:
 * { types: [[extension, count]] the text file types it skips, most files first; tooLarge: [rel] the files over the size cap }.
 * A type whose first file is binary (png, wav) is not listed.
 */
export function leftOut(root) {
  const counts = new Map();
  const tooLarge = [];
  for (const r of indexRoots(root)) {
    for (const rel of universeOf(r)) {
      if (AI_ITEM.test(rel)) continue;
      if (classify(rel)) {
        try { if (statSync(join(root, rel)).size > MAX_BYTES) tooLarge.push(rel); } catch { /* gone: nothing to name */ }
        continue;
      }
      const ext = extOf(rel);
      const seen = counts.get(ext);
      if (seen) seen.n++;
      else counts.set(ext, { n: 1, text: isText(join(root, rel)) });
    }
  }
  const types = [...counts].filter(([, v]) => v.text).map(([ext, v]) => [ext, v.n]).sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0]));
  return { types, tooLarge };
}

/** Every indexable file of the repo and its framework submodules. */
export function listIndexable(root) {
  const seen = new Set();
  const out = [];
  for (const r of indexRoots(root)) {
    for (const rel of universeOf(r)) {
      if (seen.has(rel)) continue;
      seen.add(rel);
      const rec = describe(root, rel);
      if (rec) out.push(rec);
    }
  }
  return out;
}
