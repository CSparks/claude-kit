// link-recover.mjs — self-heal a stale-incremental link failure. rustc's incremental state can go
// inconsistent (a unit pruned or half-written under a build) and the link then fails with
// `undefined symbol: anon.<hash>.<n>.llvm.<n>`; a clean build of the stale crate fixes it.
//
// `linkFailure(log)` → null | { crate, from? }: `crate` is the crate `could not compile` names (null when none), `from` the
//   crates whose rlibs the linker's `>>>` lines reference, which hold the stale units (absent when the log names none).
//   The two differ when a test crate links a stale library: `could not compile` names the test, the rlib names the library.
// `recoverLink(targetDir, failure)` → a one-line note after clearing the incremental units of `from` and `crate` (all if neither).
// `targetDirOf(log, { cwd, env })` → the target folder the failing build used: the linker's /OUT: path, else CARGO_TARGET_DIR,
//   else `<cwd>/target`; null when none exists.

import { existsSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { clearIncremental } from './incremental.mjs';

const LINK_FAILED = /linking with `[^`]+` failed/;
const ANON_UNDEFINED = /undefined symbol: anon\.[0-9a-f]+\.\d+\.llvm\./;
const COULD_NOT_COMPILE = /could not compile `([^`]+)`/;
const RLIB_FRAME = />>>\s+lib(\w+)-[0-9a-f]{16}\.rlib\(/g;
const LINKER_OUT = /\/OUT:(.+?)[\\/]+(?:debug|release)[\\/]+deps[\\/]/;

export function linkFailure(log) {
  const text = String(log);
  if (!LINK_FAILED.test(text) || !ANON_UNDEFINED.test(text)) return null;
  const m = text.match(COULD_NOT_COMPILE);
  const from = [...new Set([...text.matchAll(RLIB_FRAME)].map((f) => f[1]))];
  return { crate: m ? m[1] : null, ...(from.length ? { from } : {}) };
}

export function recoverLink(targetDir, { crate, from = [] }) {
  const crates = [...from, ...(crate ? [crate] : [])];
  const removed = clearIncremental(targetDir, crates);
  return `link failure (undefined anon.*.llvm symbol): cleared ${removed} incremental unit(s) of ${crates.length ? crates.join(', ') : 'all crates'} and retried once`;
}

export function targetDirOf(log, { cwd, env = process.env }) {
  const out = String(log).match(LINKER_OUT);
  const candidates = [out && out[1].replace(/\\\\/g, '\\'), env.CARGO_TARGET_DIR && resolve(cwd, env.CARGO_TARGET_DIR), join(cwd, 'target')];
  const found = candidates.find((dir) => dir && existsSync(dir));
  return found ? resolve(found) : null;
}
