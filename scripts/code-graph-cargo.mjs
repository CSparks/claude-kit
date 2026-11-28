// code-graph-cargo.mjs — the Cargo manifests behind code-graph's Rust resolution (KIT-T1627,
// KIT-T1630): which crate a file belongs to, and which crate root file a name used in it means.
// A dependency's `path` decides first (from `{ workspace = true }` the nearest `[workspace]`
// manifest's entry, its path relative to that manifest), so a crate reached across a workspace or
// into a submodule is the one Cargo builds; else the package or `[lib]` name across the index.
//
//   const cargo = cargoIndex(absRoot, (rel) => indexed.has(rel));
//   cargo.crateDirOf('crates/a/src/x.rs')   // -> 'crates/a' (null outside any package)
//   cargo.crateNamed('crates/a/src/x.rs', 'rg_town')   // -> 'rapid-game/.../src/lib.rs' | null

import { existsSync, readFileSync } from 'node:fs';
import { join, posix } from 'node:path';

const DEP_SECTION = /(?:^|\.)(?:dev-|build-)?dependencies(?:\.(?<alias>[\w-]+))?$/;
const DEP_FIELD = /\b(?<key>path|package)\s*=\s*"(?<value>[^"]*)"/g;
const WORKSPACE_DEP = /\bworkspace\s*=\s*true\b/;

export const crateIdent = (name) => name.replace(/-/g, '_');
const dirOf = (rel) => { const d = posix.dirname(rel); return d === '.' ? '' : d; };
const under = (dir, rel) => (dir ? `${dir}/${rel}` : rel);

export function parseManifest(text) {
  const out = { name: null, libName: null, libPath: null, workspace: false, deps: new Map() };
  const depOf = (alias) => {
    const key = crateIdent(alias);
    if (!out.deps.has(key)) out.deps.set(key, {});
    return out.deps.get(key);
  };
  const fill = (dep, body) => {
    for (const f of body.matchAll(DEP_FIELD)) dep[f.groups.key] = f.groups.value;
    if (WORKSPACE_DEP.test(body)) dep.workspace = true;
  };
  let section = '';
  for (const raw of text.split(/\r?\n/)) {
    const line = raw.replace(/\s#.*$/, '').trim();
    const sec = line.match(/^\[\[?(?<name>[^\]]+)\]\]?$/);
    if (sec) {
      section = sec.groups.name.trim();
      if (section === 'workspace' || section.startsWith('workspace.')) out.workspace = true;
      continue;
    }
    const kv = line.match(/^(?<key>[\w-]+)\s*=\s*"(?<value>[^"]*)"/);
    if (kv && section === 'package' && kv.groups.key === 'name') out.name = kv.groups.value;
    if (kv && section === 'lib' && kv.groups.key === 'name') out.libName = kv.groups.value;
    if (kv && section === 'lib' && kv.groups.key === 'path') out.libPath = kv.groups.value;
    const dep = section.match(DEP_SECTION);
    if (!dep) continue;
    if (dep.groups.alias) { fill(depOf(dep.groups.alias), line); continue; }
    const entry = line.match(/^(?<alias>[\w-]+)\s*=\s*\{(?<body>.*)\}/);
    if (entry) fill(depOf(entry.groups.alias), entry.groups.body);
  }
  return out;
}

export function cargoIndex(absRoot, has) {
  const manifests = new Map();
  const manifestAt = (dir) => {
    if (!manifests.has(dir)) {
      const file = join(absRoot, dir, 'Cargo.toml');
      manifests.set(dir, existsSync(file) ? parseManifest(readFileSync(file, 'utf8')) : null);
    }
    return manifests.get(dir);
  };
  const nearest = (dir, want) => {
    for (let d = dir; ; d = dirOf(d)) {
      if (want(manifestAt(d))) return d;
      if (!d) return null;
    }
  };
  const crateDirs = new Map();
  const crateDirOf = (rel) => {
    const dir = dirOf(rel);
    if (!crateDirs.has(dir)) crateDirs.set(dir, nearest(dir, (m) => m && m.name));
    return crateDirs.get(dir);
  };
  const libRootAt = (dir) => {
    const m = manifestAt(dir);
    if (!m || !m.name) return null;
    const lib = posix.normalize(under(dir, m.libPath || 'src/lib.rs'));
    return has(lib) ? lib : null;
  };

  let byName = null;
  const crateByName = (name) => {
    if (!byName) {
      byName = new Map();
      for (const [dir, m] of manifests) {
        const lib = m && m.name ? libRootAt(dir) : null;
        if (!lib) continue;
        byName.set(crateIdent(m.name), lib);
        if (m.libName) byName.set(crateIdent(m.libName), lib);
      }
    }
    return byName.get(name) || null;
  };

  function crateNamed(from, name) {
    const dir = crateDirOf(from);
    let dep = dir === null ? null : manifestAt(dir).deps.get(name);
    let base = dir;
    if (dep && dep.workspace) {
      const ws = nearest(dir, (m) => m && m.workspace && m.deps.has(name));
      if (ws !== null) {
        const shared = manifestAt(ws).deps.get(name);
        dep = { ...shared, package: dep.package || shared.package };
        base = ws;
      }
    }
    const viaPath = dep && dep.path ? libRootAt(posix.normalize(under(base, dep.path))) : null;
    return viaPath || crateByName(dep && dep.package ? crateIdent(dep.package) : name);
  }

  return { crateDirOf, manifestAt, crateNamed };
}
