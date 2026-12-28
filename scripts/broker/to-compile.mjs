// to-compile.mjs — the dependencies a cargo command still has to compile into its target folder
// (rust/crates/kit-broker/src/slots/to_compile.rs). A dependency is compiled when the profile's deps folder holds an
// artifact under its library name: code (rlib or a dynamic library) for a command that generates code, metadata too for
// one that only checks.
//
//   missingDependencies({ args, sub, targetDir, cwd, cargo }) -> how many dependencies have nothing compiled there; 0 when
//     the metadata cannot be read
import { readdirSync } from 'node:fs';
import { join } from 'node:path';
import { builtKinds } from './cargo-build-kinds.mjs';
import { readPlatformMetadata, workspaceArgs } from './cargo-metadata-read.mjs';
import { dependencyLibs, selection } from './cargo-scope-dirs.mjs';

const METADATA_ONLY = new Set(['check', 'clippy', 'doc']);
const CODE = new Set(['rlib', 'dll', 'so', 'dylib']);
const METADATA = 'rmeta';
const PROFILE_DIRS = { dev: 'debug', test: 'debug', release: 'release', bench: 'release' };

const own = (args) => (args.includes('--') ? args.slice(0, args.indexOf('--')) : args);

// The value of `--name value` or `--name=value`, cargo's own flags only.
function flag(args, name) {
  const list = own(args);
  const at = list.findIndex((a) => a === name || a.startsWith(`${name}=`));
  if (at < 0) return null;
  return list[at] === name ? list[at + 1] ?? null : list[at].slice(name.length + 1);
}

function profileDir(args) {
  const named = flag(args, '--profile');
  if (named) return PROFILE_DIRS[named] ?? named;
  return own(args).some((a) => a === '--release' || a === '-r') ? 'release' : 'debug';
}

function compiled(args, targetDir, metadataOnly) {
  const profile = profileDir(args);
  const triple = flag(args, '--target');
  const folders = [join(targetDir, profile, 'deps'), ...(triple ? [join(targetDir, triple, profile, 'deps')] : [])];
  const names = new Set();
  for (const folder of folders) {
    let files;
    try { files = readdirSync(folder); } catch { continue; }
    for (const file of files) {
      const dot = file.lastIndexOf('.');
      const extension = file.slice(dot + 1);
      const dash = file.lastIndexOf('-', dot);
      if (dot < 0 || dash < 0 || !(CODE.has(extension) || (metadataOnly && extension === METADATA))) continue;
      const name = file.slice(0, dash);
      names.add(name);
      names.add(name.replace(/^lib/, ''));
    }
  }
  return names;
}

export function missingDependencies({ args, sub, targetDir, cwd, cargo = 'cargo' }) {
  if (!targetDir) return 0;
  // Another platform's packages are never built, so they would count as missing for ever.
  const meta = readPlatformMetadata(args, cwd, cargo);
  if (!meta) return 0;
  const wanted = dependencyLibs(meta, selection(args), workspaceArgs(args, cwd).cwd, builtKinds(args));
  const found = compiled(args, targetDir, METADATA_ONLY.has(sub));
  return wanted.filter((name) => !found.has(name)).length;
}
