// link-recover.mjs — self-heal a stale-incremental link failure. rustc's incremental state can go
// inconsistent (a unit pruned or half-written under a build) and the link then fails with
// `undefined symbol: anon.<hash>.<n>.llvm.<n>`; a clean build of the stale crate fixes it.
//
// `linkFailure(log)` → null | { crate, from? }: `crate` is the crate `could not compile` names (null when none), `from` the
//   crates whose rlibs the linker's `>>>` lines reference, which hold the stale units (absent when the log names none).
//   The two differ when a test crate links a stale library: `could not compile` names the test, the rlib names the library.
// `recoverLink(targetDir, failure)` → a one-line note after clearing the incremental units of `from` and `crate` (all if neither).
//   Crate names read from the log are plain crate-name characters only; a log naming any other is no recoverable failure.
// `targetDirOf(log, { cwd, root, env })` → the real path of the target folder the failing build used: the linker's /OUT: path, else
//   CARGO_TARGET_DIR, else `<cwd>/target`; null when none passes the checks below.

import { realpathSync } from 'node:fs';
import { isAbsolute, join, relative, resolve, sep } from 'node:path';
import { clearIncremental } from './incremental.mjs';

const LINK_FAILED = /linking with `[^`]+` failed/;
const ANON_UNDEFINED = /undefined symbol: anon\.[0-9a-f]+\.\d+\.llvm\./;
const COULD_NOT_COMPILE = /could not compile `([^`]+)`/;
const RLIB_FRAME = />>>\s+lib(\w+)-[0-9a-f]{16}\.rlib\(/g;
const LINKER_OUT = /\/OUT:(.+?)[\\/]+(?:debug|release)[\\/]+deps[\\/]/;
const UNC_PATH = /^[\\/]{2}/;
const CRATE_NAME = /^[A-Za-z0-9_-]+$/;

export function linkFailure(log) {
  const text = String(log);
  if (!LINK_FAILED.test(text) || !ANON_UNDEFINED.test(text)) return null;
  const m = text.match(COULD_NOT_COMPILE);
  if (m && !CRATE_NAME.test(m[1])) return null;
  const from = [...new Set([...text.matchAll(RLIB_FRAME)].map((f) => f[1]).filter((name) => CRATE_NAME.test(name)))];
  return { crate: m ? m[1] : null, ...(from.length ? { from } : {}) };
}

export function recoverLink(targetDir, { crate, from = [] }) {
  const crates = [...from, ...(crate ? [crate] : [])];
  const removed = clearIncremental(targetDir, crates);
  return `link failure (undefined anon.*.llvm symbol): cleared ${removed} incremental unit(s) of ${crates.length ? crates.join(', ') : 'all crates'} and retried once`;
}

const realOf = (p) => { try { return realpathSync.native(p); } catch { return null; } };
const within = (dir, outer) => { const rel = relative(outer, dir); return rel === '' || (rel.split(sep)[0] !== '..' && !isAbsolute(rel)); };

// The log is untrusted text: its path is used only when it is not a UNC or device path and, once links are followed, is the configured
// CARGO_TARGET_DIR or lies inside the run's checkout `root`. <cwd>/target stands in under the same containment.
export function targetDirOf(log, { cwd, root = cwd, env = process.env }) {
  const rootReal = realOf(root);
  const configured = env.CARGO_TARGET_DIR ? realOf(resolve(cwd, env.CARGO_TARGET_DIR)) : null;
  const accepted = (dir) => {
    const real = dir && realOf(dir);
    return real && ((configured && within(real, configured) && within(configured, real)) || (rootReal && within(real, rootReal))) ? real : null;
  };
  const out = String(log).match(LINKER_OUT);
  const fromLog = out && !UNC_PATH.test(out[1]) ? accepted(out[1].replace(/\\\\/g, '\\')) : null;
  return fromLog || configured || accepted(join(cwd, 'target')) || null;
}
