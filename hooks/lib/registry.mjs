// Machine-local project registry: maps each project name -> its repo path ON THIS MACHINE,
// plus the central data root when one is in use and the unbounded catch-all store's .ai path.
// NOT committed anywhere — repo paths are machine-specific (Windows drive letters vs macOS
// paths) while the .ai data syncs across machines, so a path written on one machine would be
// a lie on the other. Self-healed by
// orient whenever a project is opened (T-001). Best-effort: a read returns an empty registry
// on any error; a write never throws.
// CLAUDE_KIT_REGISTRY overrides the path so the test harness can isolate from the real one.
// Resolved at CALL TIME (not frozen at import) so an in-process test can set the override
// after this module loads — same reason the hooks read stdin per-invocation.

import { existsSync, readFileSync, writeFileSync, mkdirSync, readdirSync, realpathSync } from 'node:fs';
import { join, dirname, relative } from 'node:path';
import { homedir, tmpdir } from 'node:os';
import { fileURLToPath } from 'node:url';
import './under-test.mjs';

export function registryPath() {
  return process.env.CLAUDE_KIT_REGISTRY || join(homedir(), '.claude', 'claude-kit-projects.json');
}
export const REGISTRY = registryPath();

export function readRegistry() {
  try {
    const r = JSON.parse(readFileSync(registryPath(), 'utf8'));
    return {
      dataRoot: r.dataRoot || null, unbounded: r.unbounded || null, user: r.user || null, kitRepo: r.kitRepo || null,
      projects: r.projects || {}, excluded: Array.isArray(r.excluded) ? r.excluded : [],
      trustedScripts: Array.isArray(r.trustedScripts) ? r.trustedScripts : [],
    };
  } catch {
    return { dataRoot: null, user: null, kitRepo: null, projects: {}, excluded: [], trustedScripts: [] };
  }
}

// `kitRepo` is the one checkout the machine runs the kit's web page server from; `trustedScripts` lists the repo roots
// whose own scripts a hook may run. Both are trust anchors: only scripts/registry-set.mjs writes them, so recordProject
// (which runs on repo content) carries them along and never sets them.

// One project's .ai store directory, or '' when it has none. A project's store lives either in its repo
// (<repo>/.ai) or in the central data root (<dataRoot>/projects/<name>, which IS the .ai dir, not a parent of one);
// the one holding a config.yml wins, preferring the repo (a checkout .ai with agent rosters only is no store; it is
// the last resort when neither holds a config).
export function projectAiDir(name, reg = readRegistry()) {
  const repo = reg.projects[name];
  const repoAi = repo ? join(repo, '.ai') : null;
  const centralAi = reg.dataRoot ? join(reg.dataRoot, 'projects', name) : null;
  if (repoAi && existsSync(join(repoAi, 'config.yml'))) return repoAi;
  if (centralAi && existsSync(join(centralAi, 'config.yml'))) return centralAi;
  return repoAi && existsSync(repoAi) ? repoAi : '';
}

// Every known project's .ai store directory, across ALL scopes — the cross-project
// enumeration shared by survey (briefing) and the cache hydrator (KIT-T031).
// Returns { name, aiDir } per project with stores. Best-effort: any unreadable entry is skipped, never thrown.
export function projectAiDirs() {
  const reg = readRegistry();
  const names = new Set(Object.keys(reg.projects));
  if (reg.dataRoot) {
    try {
      for (const d of readdirSync(join(reg.dataRoot, 'projects'), { withFileTypes: true })) {
        if (d.isDirectory()) names.add(d.name);
      }
    } catch {
      /* no central data dir — registry-only */
    }
  }
  const out = [];
  for (const name of names) {
    const aiDir = projectAiDir(name, reg);
    if (aiDir) out.push({ name, aiDir });
  }
  return out;
}

// A checkout under the OS temp dir is a test fixture; the real registry never learns it. A test names its own
// registry with CLAUDE_KIT_REGISTRY, which lifts the refusal.
function isTempCheckout(repoRoot) {
  try {
    const rel = relative(realpathSync.native(tmpdir()), realpathSync.native(String(repoRoot)));
    return rel !== '' && !rel.startsWith('..') && !/^[A-Za-z]:/.test(rel);
  } catch { return false; }
}

const realDir = (path) => {
  try { return realpathSync.native(String(path)); } catch { return null; }
};
const sameDir = (a, b) => !!realDir(a) && realDir(a) === realDir(b);

/** True when `root` is a repo the maintainer listed with `registry-set.mjs trust-scripts`. */
export const isTrustedScriptRoot = (root, reg = readRegistry()) => reg.trustedScripts.some((p) => sameDir(p, root));

export const SET_COMMAND = join(dirname(fileURLToPath(import.meta.url)), '..', '..', 'scripts', 'registry-set.mjs');

export function writeRegistry(reg) {
  const p = registryPath();
  mkdirSync(dirname(p), { recursive: true });
  writeFileSync(p, JSON.stringify(reg, null, 2) + '\n');
}

// The registry decides which `.ai` links the anchor writer trusts, and recordProject runs on repo content
// (the `.claude-project` name, where `.ai` points). So an existing dataRoot is never replaced, and an existing
// name is never moved to another repo while its recorded path still exists; the maintainer does either on purpose.
// Returns the refusal line, or '' when the record may go ahead.
function conflictWith(reg, name, repoRoot, dataRoot) {
  if (dataRoot && reg.dataRoot && !sameDir(dataRoot, reg.dataRoot)) {
    return `registry: this repo's .ai leads to data repo ${dataRoot} but the registry names ${reg.dataRoot}; nothing recorded. To change it on purpose: node "${SET_COMMAND}" data-root "${dataRoot}"`;
  }
  const known = reg.projects[name];
  if (known && !sameDir(known, repoRoot) && realDir(known)) {
    return `registry: project ${name} is recorded at ${known} and this repo is ${repoRoot}; nothing recorded. To move it on purpose: node "${SET_COMMAND}" project ${name} "${repoRoot}"`;
  }
  return '';
}

export function recordProject(name, repoRoot, dataRoot) {
  if (!name || !repoRoot) return;
  if (!process.env.CLAUDE_KIT_REGISTRY && isTempCheckout(repoRoot)) return;
  try {
    const reg = readRegistry();
    const refusal = conflictWith(reg, name, repoRoot, dataRoot);
    if (refusal) {
      process.stderr.write(`${refusal}\n`);
      return;
    }
    let changed = false;
    if (reg.projects[name] !== repoRoot) {
      reg.projects[name] = repoRoot;
      changed = true;
    }
    if (dataRoot && reg.dataRoot !== dataRoot) {
      reg.dataRoot = dataRoot;
      changed = true;
    }
    if (changed) writeRegistry(reg);
  } catch {
    /* registry is best-effort — never break a hook */
  }
}

// Pin the unbounded catch-all store's `.ai` path. Kept beside dataRoot because it is the same
// kind of fact: a machine-specific location the kit's data lives at, never committed.
export function recordUnbounded(aiDir) {
  if (!aiDir) return;
  try {
    const reg = readRegistry();
    if (reg.unbounded === aiDir) return;
    reg.unbounded = aiDir;
    writeRegistry(reg);
  } catch {
    /* registry is best-effort — never break a hook */
  }
}
