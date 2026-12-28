// Locating the thing a path belongs to: the code project (projectRoot), the .ai
// STORE that owns it (storeRoot), the central data repo behind a junctioned .ai
// (centralDataRoot), plus the path classifiers every quality gate shares.

import { existsSync, readFileSync, realpathSync, statSync } from 'node:fs';
import { join, dirname, basename } from 'node:path';
import './under-test.mjs';
import './store-record.mjs';
import { git, gitTry } from './exec.mjs';
import { repoTop } from './repo-fs.mjs';

// A Bash/PowerShell hook sets the directory its command acts in (stdin.mjs), so the repo is the one the command touches.
let shellCwd = null;
export const setShellCwd = (dir) => { shellCwd = dir; };

// Every hook asks this, so it is read from the folders; git is asked only where they cannot say (KIT-T2254).
export function gitRoot(cwd = shellCwd || process.cwd()) {
  return repoTop(cwd) ?? git(['rev-parse', '--show-toplevel'], cwd).trim();
}

function insideARepo(dir) {
  for (let at = dir; ; at = dirname(at)) {
    if (existsSync(join(at, '.git'))) return true;
    if (dirname(at) === at) return false;
  }
}

// The superproject of the repo at `root`, '' when none. A superproject holds its submodule in its own work tree, so with
// no `.git` above `root` git is not asked.
export function superprojectOf(root) {
  return insideARepo(dirname(root)) ? git(['rev-parse', '--show-superproject-working-tree'], root).trim() : '';
}

const isDirectory = (path) => {
  try { return statSync(path).isDirectory(); } catch { return false; }
};

// The nearest ancestor of `file` that is an existing DIRECTORY: a write that creates new folders has no directory for
// `git rev-parse` to run in yet, and a parent that is a file (`docker-compose.yml/any.rs`) is no working directory.
function nearestDirectory(file) {
  let dir = dirname(file);
  while (!isDirectory(dir) && dirname(dir) !== dir) dir = dirname(dir);
  return dir;
}

// The git root of the repo holding `file`, found from its nearest existing ancestor directory.
export function gitRootOfFile(file) {
  return gitRoot(nearestDirectory(file));
}

// gitRootOfFile that tells "no repository here" ('') from a git call that failed (it throws): a gate that reads a failed
// call as "outside any repo" waves a delete through (KIT-T1271).
export function gitRootOfFileChecked(file) {
  const dir = nearestDirectory(file);
  const found = gitTry(['rev-parse', '--show-toplevel'], dir);
  if (found.ok) return found.out.trim();
  if (/not a git repository/i.test(found.out)) return '';
  throw new Error(`git could not be run in ${dir}: ${String(found.out).trim().slice(0, 200)}`);
}

// A repo has adopted the workflow iff it has .ai/ (or a legacy root ROADMAP.md).
// Every hook no-ops on unadopted repos, so the global install never interferes.
export function adopted(root) {
  return !!root && (existsSync(join(root, '.ai')) || existsSync(join(root, 'ROADMAP.md')));
}

// A project's canonical name: the .claude-project pointer (centralized projects) else the
// repo's directory name (local projects).
export function projectName(root) {
  try {
    const m = readFileSync(join(root, '.claude-project'), 'utf8').match(/^project:[ \t]*(.+)$/m);
    if (m) return m[1].trim();
  } catch {
    /* no pointer — a local project; fall back to the dir name */
  }
  return basename(root);
}

// The central data repo holding this project's .ai (the junction/symlink target), or
// null when .ai lives in-repo (local mode) / doesn't exist.
export function centralDataRoot(projRoot) {
  try {
    const ai = join(projRoot, '.ai');
    if (!existsSync(ai)) return null;
    const top = git(['-C', realpathSync(ai), 'rev-parse', '--show-toplevel']).trim();
    if (top && realpathSync(top) !== realpathSync(projRoot)) return top;
  } catch {
    /* not a junction / not a repo */
  }
  return null;
}

// Nearest ancestor whose <dir>/.ai/config.yml exists — the project whose STORE a file
// belongs to (cap/ingest semantics; distinct from projectRoot's code-project markers).
export function storeRoot(start) {
  let dir = start;
  for (;;) {
    if (existsSync(join(dir, '.ai', 'config.yml'))) return dir;
    const parent = dirname(dir);
    if (parent === dir) return null;
    dir = parent;
  }
}

const ROOT_MARKERS = ['package.json', 'pyproject.toml', 'Cargo.toml', 'go.mod', 'CMakeLists.txt', '.git'];

// Nearest ancestor holding a project marker; falls back to the start dir.
export function projectRoot(startDir) {
  let dir = startDir;
  for (;;) {
    if (ROOT_MARKERS.some((m) => existsSync(join(dir, m)))) return dir;
    const parent = dirname(dir);
    if (parent === dir) return startDir;
    dir = parent;
  }
}

// Generated/dependency trees no quality check should touch.
export const VENDORED = /\/(node_modules|vendor|\.venv|venv|dist|build|target|\.git)\//;

// Lockfiles / dependency manifests no content check should touch (KIT-T059 — was
// duplicated verbatim in pre-write and lint).
export const LOCKFILES = /(\.lock|\.sum)$|(package-lock\.json|yarn\.lock|pnpm-lock\.yaml|Cargo\.lock|poetry\.lock|uv\.lock)$/;

// A path inside a project's .ai workflow store (tickets, decisions, rosters), absolute or repo-relative: record-keeping,
// never source a writer is changing.
export const isStorePath = (p) => /(?:^|\/)\.ai\//.test(String(p).replace(/\\/g, '/'));

// Lowercased extension of a path's basename, '' when none.
export function fileExt(p) {
  const b = basename(String(p).replace(/\\/g, '/'));
  return b.includes('.') ? b.split('.').pop().toLowerCase() : '';
}
