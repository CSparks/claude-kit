// framework-drift/discover.mjs — every checkout of a framework on this machine (KIT-D202, KIT-D203): the framework's submodule
// directory of each registered project, each registered project that is the framework itself, and every folder beside the
// registered projects that holds the submodule directory or is named like the framework (`rapid-game`, `rapid-game-refactor`).
//
//   frameworkCheckouts({ frameworks, registry }) -> [{ framework, path, registered }]   registry order, one entry per real directory
//     registered  true for a registered project and for a REAL submodule of one: the project's `.gitmodules` lists the path and the
//                 folder's `.git` file points into the project's `.git/modules/<name>` (the session's own project is registered at
//                 session start); false for a folder found only by its name, beside the projects or inside one. Git runs only
//                 where it is true (KIT-T2037, KIT-T2052).
//
// Only directories with a `.git` entry count; a registry root marked excluded is never listed. Reads directory names only.
// The system temp folder is never scanned as a folder of projects: what sits beside a project registered there is throwaway.

import { existsSync, readdirSync, readFileSync, realpathSync, statSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { basename, dirname, isAbsolute, join, resolve } from 'node:path';
import { loadFrameworks } from '../../../lib/frameworks.mjs';
import { readRegistry } from '../../../lib/registry.mjs';

const GITMODULES_PATH = /^\s*path\s*=\s*(.+?)\s*$/gm;
const GITDIR_LINE = /^gitdir:\s*(.+?)\s*$/m;
const normal = (path) => resolve(path).replace(/\\/g, '/').toLowerCase();
const isRepo = (dir) => existsSync(join(dir, '.git'));

// The long, real form of a path, so a Windows short name (`CHRISS~1`) and the long name compare equal.
function realKey(dir) {
  try { return normal(realpathSync.native(dir)); } catch { return normal(dir); }
}

function childDirs(dir) {
  try { return readdirSync(dir, { withFileTypes: true }).filter((e) => e.isDirectory()).map((e) => join(dir, e.name)); } catch { return []; }
}

/** The project's own git directory: its `.git` directory, or the target of its `gitdir:` file; null when it has neither. */
function projectGitDir(project) {
  const dotGit = join(project, '.git');
  if (statSync(dotGit).isDirectory()) return dotGit;
  const target = GITDIR_LINE.exec(readFileSync(dotGit, 'utf8'))?.[1];
  return target ? (isAbsolute(target) ? target : resolve(project, target)) : null;
}

/** Whether `<project>/<name>` is a real submodule of the project: its `.gitmodules` lists the path and the folder's `.git` file points into the project's modules folder for it. */
export function isSubmoduleOf(project, name) {
  try {
    const listed = [...readFileSync(join(project, '.gitmodules'), 'utf8').matchAll(GITMODULES_PATH)].some((m) => m[1].replace(/\\/g, '/').replace(/^\.\//, '') === name);
    const gitDir = projectGitDir(project);
    const target = GITDIR_LINE.exec(readFileSync(join(project, name, '.git'), 'utf8'))?.[1];
    if (!listed || !gitDir || !target) return false;
    const pointed = realKey(isAbsolute(target) ? target : resolve(project, name, target));
    const modules = realKey(join(gitDir, 'modules', name));
    return pointed === modules || pointed.startsWith(`${modules}/`);
  } catch {
    return false;
  }
}

const namedLike = (dir, name) => basename(dir) === name || basename(dir).startsWith(`${name}-`);

export function frameworkCheckouts({ frameworks = loadFrameworks(), registry = readRegistry() } = {}) {
  const projects = Object.values(registry.projects).filter(Boolean).map((p) => resolve(p));
  const excluded = registry.excluded.map(normal);
  const temp = realKey(tmpdir());
  const beside = [...new Set(projects.map(dirname))].filter((parent) => realKey(parent) !== temp);
  const seen = new Set();
  const found = [];
  const trusted = new Set();
  const add = (framework, dir) => {
    if (!isRepo(dir) || excluded.some((root) => normal(dir).startsWith(root))) return;
    const key = realKey(dir);
    if (seen.has(key)) return;
    seen.add(key);
    found.push({ framework: framework.name, path: resolve(dir), registered: trusted.has(key) });
  };
  for (const framework of frameworks.filter((f) => f.submodule)) {
    const name = framework.submodule;
    for (const project of projects) {
      trusted.add(realKey(project));
      if (isSubmoduleOf(project, name)) trusted.add(realKey(join(project, name)));
    }
    for (const project of projects) {
      if (basename(project) === name) add(framework, project);
      add(framework, join(project, name));
    }
    for (const parent of beside) {
      for (const child of childDirs(parent)) {
        add(framework, join(child, name));
        if (namedLike(child, name)) add(framework, child);
      }
    }
  }
  return found;
}
