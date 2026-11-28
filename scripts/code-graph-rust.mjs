// code-graph-rust.mjs — resolves the Rust paths rustImports extracts to repo files (KIT-T1627):
// `mod x;` (with `#[path]`), `crate::`, `self::`, `super::`, a child module named bare, and
// other workspace crates by their Cargo package or `[lib]` name (dependency renames included).
// A path walks module files as far as they go; a leftover name that one `pub use` in the landed
// file re-exports adds that target too, one level deep.
//
//   const resolve = rustResolver(absRoot, files);   // files: code-graph file records
//   resolve('src/a.rs', 'crate::ring::Strip')        // -> ['src/ring.rs']

import { existsSync, readFileSync } from 'node:fs';
import { join, posix } from 'node:path';

const CRATE_ROOT_DIRS = /^(?:tests|examples|benches|src\/bin)\/[^/]+\.rs$/;
const ROOT_NAMES = new Set(['lib.rs', 'main.rs', 'build.rs']);

const dirOf = (rel) => { const d = posix.dirname(rel); return d === '.' ? '' : d; };
const under = (dir, rel) => (dir ? `${dir}/${rel}` : rel);
const baseOf = (rel) => posix.basename(rel);
const crateIdent = (name) => name.replace(/-/g, '_');

export function parseManifest(text) {
  const out = { name: null, libName: null, libPath: null, renames: new Map() };
  let section = '';
  for (const raw of text.split(/\r?\n/)) {
    const line = raw.replace(/\s#.*$/, '').trim();
    const sec = line.match(/^\[\[?(?<name>[^\]]+)\]\]?$/);
    if (sec) { section = sec.groups.name.trim(); continue; }
    const kv = line.match(/^(?<key>[\w-]+)\s*=\s*"(?<value>[^"]*)"/);
    if (kv && section === 'package' && kv.groups.key === 'name') out.name = kv.groups.value;
    if (kv && section === 'lib' && kv.groups.key === 'name') out.libName = kv.groups.value;
    if (kv && section === 'lib' && kv.groups.key === 'path') out.libPath = kv.groups.value;
    const dep = section.match(/(?:^|\.)(?:dev-|build-)?dependencies(?:\.(?<alias>[\w-]+))?$/);
    if (!dep) continue;
    if (dep.groups.alias && kv && kv.groups.key === 'package') {
      out.renames.set(crateIdent(dep.groups.alias), crateIdent(kv.groups.value));
    }
    const inline = line.match(/^(?<alias>[\w-]+)\s*=\s*\{.*\bpackage\s*=\s*"(?<pkg>[^"]+)"/);
    if (inline) out.renames.set(crateIdent(inline.groups.alias), crateIdent(inline.groups.pkg));
  }
  return out;
}

export function rustResolver(absRoot, files) {
  const fileSet = new Set(files.map((f) => f.path));
  const byPath = new Map(files.map((f) => [f.path, f]));
  const has = (rel) => fileSet.has(rel);

  const manifestDirCache = new Map();
  const manifests = new Map();
  function crateDirOf(rel) {
    const dir = dirOf(rel);
    if (manifestDirCache.has(dir)) return manifestDirCache.get(dir);
    let found = null;
    const file = join(absRoot, dir, 'Cargo.toml');
    if (existsSync(file)) {
      const m = parseManifest(readFileSync(file, 'utf8'));
      if (m.name) { found = dir; manifests.set(dir, m); }
    }
    if (found === null && dir) found = crateDirOf(dir);
    manifestDirCache.set(dir, found);
    return found;
  }

  const rustFiles = files.filter((f) => f.lang === 'rust').map((f) => f.path);
  const crates = new Map();
  for (const rel of rustFiles) crateDirOf(rel);
  for (const [dir, m] of manifests) {
    const lib = posix.normalize(under(dir, m.libPath || 'src/lib.rs'));
    if (!has(lib)) continue;
    crates.set(crateIdent(m.name), lib);
    if (m.libName) crates.set(crateIdent(m.libName), lib);
  }
  const crateNamed = (from, name) => {
    const dir = crateDirOf(from);
    const renamed = dir !== null ? manifests.get(dir).renames.get(name) : undefined;
    return crates.get(renamed || name) || null;
  };

  function isRootShaped(rel) {
    if (ROOT_NAMES.has(baseOf(rel))) return true;
    const dir = crateDirOf(rel);
    if (dir === null) return false;
    const inCrate = dir ? rel.slice(dir.length + 1) : rel;
    return CRATE_ROOT_DIRS.test(inCrate);
  }
  const childDir = (rel) => (baseOf(rel) === 'mod.rs' || isRootShaped(rel)
    ? dirOf(rel) : under(dirOf(rel), baseOf(rel).replace(/\.rs$/, '')));
  const conventionalChild = (rel, name) => {
    const dir = childDir(rel);
    return [under(dir, `${name}.rs`), under(dir, `${name}/mod.rs`)].find(has) || null;
  };

  const declared = new Map();
  const parents = new Map();
  for (const from of rustFiles) {
    for (const spec of byPath.get(from).imports) {
      const decl = spec.match(/^mod (?<name>\w+)(?: @(?<path>.+))?$/);
      if (!decl) continue;
      const { name, path } = decl.groups;
      const target = path ? posix.normalize(under(dirOf(from), path)) : conventionalChild(from, name);
      if (!target || !has(target)) continue;
      if (!declared.has(from)) declared.set(from, new Map());
      declared.get(from).set(name, target);
      if (!parents.has(target)) parents.set(target, from);
    }
  }
  const moduleChild = (rel, name) => declared.get(rel)?.get(name) || conventionalChild(rel, name);

  function parentOf(rel) {
    if (parents.has(rel)) return parents.get(rel);
    if (isRootShaped(rel)) return null;
    const dir = baseOf(rel) === 'mod.rs' ? dirOf(dirOf(rel)) : dirOf(rel);
    const owners = [`${dir}.rs`, under(dir, 'mod.rs'), under(dir, 'lib.rs'), under(dir, 'main.rs')];
    return owners.find((o) => o !== rel && has(o)) || null;
  }

  function crateRootOf(rel) {
    let top = rel;
    const seen = new Set([rel]);
    for (let up = parentOf(top); up && !seen.has(up); up = parentOf(top)) { seen.add(up); top = up; }
    if (isRootShaped(top)) return top;
    const dir = crateDirOf(rel);
    if (dir === null) return null;
    return [under(dir, manifests.get(dir).libPath || 'src/lib.rs'), under(dir, 'src/main.rs')]
      .map((p) => posix.normalize(p)).find(has) || null;
  }

  function reexported(file, name) {
    const out = [];
    for (const r of byPath.get(file)?.reexports || []) {
      if (r.name === name) out.push(...resolve(file, r.spec, false));
      else if (r.name === '*') {
        const mod = resolve(file, r.spec, false).pop();
        if (!mod) continue;
        const child = moduleChild(mod, name);
        if (child) out.push(child);
        else if (byPath.get(mod)?.symbols.some((s) => s.name === name)) out.push(mod);
      }
    }
    return out;
  }

  function start(from, segs, externOnly) {
    const [first, ...rest] = segs;
    if (first === 'crate') return { base: crateRootOf(from), rest };
    if (first === 'self') return { base: from, rest };
    if (first === 'super') {
      let base = from;
      let i = 0;
      while (base && segs[i] === 'super') { base = parentOf(base); i++; }
      return { base, rest: segs.slice(i) };
    }
    if (!externOnly && moduleChild(from, first)) return { base: from, rest: segs };
    return { base: crateNamed(from, first), rest };
  }

  function resolve(from, spec, follow = true) {
    const decl = spec.match(/^mod (?<name>\w+)/);
    if (decl) return [declared.get(from)?.get(decl.groups.name)].filter(Boolean);
    const segs = spec.split('::').filter((s) => s && s !== '*');
    if (!segs.length) return [];
    const { base, rest } = start(from, segs, spec.startsWith('::'));
    if (!base) return [];
    let cur = base;
    const extra = [];
    for (const seg of rest) {
      const child = moduleChild(cur, seg);
      if (child) { cur = child; continue; }
      if (follow) extra.push(...reexported(cur, seg));
      break;
    }
    return [...new Set([cur, ...extra])].filter((t) => t !== from);
  }

  return resolve;
}

const IN_CRATE = /^(?:(?:crate|self|super)(?:::|$)|mod )/;

// One Rust file's edges: each import resolved to files, an unresolved one kept as an external node
// unless it names the file's own crate, plus each qualified path in code that resolves.
export function rustEdges(file, resolve) {
  const edges = new Map();
  const edge = (to, kind, external) => ({ from: file.path, to, kind, external });
  for (const spec of file.imports) {
    const targets = resolve(file.path, spec);
    if (!targets.length && !IN_CRATE.test(spec)) edges.set(spec, edge(spec, 'import', true));
    for (const t of targets) edges.set(t, edge(t, 'import', false));
  }
  for (const spec of file.paths || []) {
    for (const t of resolve(file.path, spec)) if (!edges.has(t)) edges.set(t, edge(t, 'path', false));
  }
  return [...edges.values()];
}
