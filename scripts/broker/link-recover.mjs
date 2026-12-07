// link-recover.mjs — self-heal a stale-incremental link failure. rustc's incremental state can go
// inconsistent (a unit pruned or half-written under a build) and the link then fails with
// `undefined symbol: anon.<hash>.<n>.llvm.<n>`; a clean build of the stale crate fixes it.
//
// `linkFailure(log)` → null | { crate, from? }: `crate` is the crate `could not compile` names (null when none), `from` the
//   crates whose rlibs the linker's `>>>` lines reference, which hold the stale units (absent when the log names none).
//   The two differ when a test crate links a stale library: `could not compile` names the test, the rlib names the library.
// `recoverLink(targetDir, failure)` → a one-line note after clearing the incremental units of `from` and `crate` (all if neither).
//   Crate names read from the log are plain crate-name characters only; a log naming any other is no recoverable failure.
// `targetDirOf(log, { cwd, root, env, platform?, realpath? })` → the real path of the target folder the failing build used: the
//   linker's /OUT: path, else CARGO_TARGET_DIR, else `<cwd>/target`; null when none passes the checks below.

import { realpathSync } from 'node:fs';
import { posix, win32 } from 'node:path';
import { clearIncremental } from './incremental.mjs';

const LINK_FAILED = /linking with `[^`]+` failed/;
const ANON_UNDEFINED = /undefined symbol: anon\.[0-9a-f]+\.\d+\.llvm\./;
const COULD_NOT_COMPILE = /could not compile `([^`]+)`/;
const RLIB_FRAME = />>>\s+lib(\w+)-[0-9a-f]{16}\.rlib\(/g;
const LINKER_OUT = /\/OUT:(.+?)[\\/]+(?:debug|release)[\\/]+deps[\\/]/;
const DRIVE_ABSOLUTE = /^[A-Za-z]:[\\/][^<>:"|?*\0]*$/;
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

const pathsOf = (platform) => (platform === 'win32' ? win32 : posix);

// The log path as the one value that is judged and used: un-escaped, then an allowlist. Windows takes a drive-absolute path only (a
// letter, a colon, a slash; no `\??\`, `\\?\`, `\\.\`, share, drive-relative or stream form); other systems an absolute path not
// starting with `//`. Returns the normalized text, or null.
function logPath(raw, platform) {
  const text = raw.replace(/\\\\/g, '\\');
  if (platform === 'win32') return DRIVE_ABSOLUTE.test(text) ? win32.normalize(text) : null;
  return text.startsWith('/') && !text.startsWith('//') && !text.includes('\0') ? posix.normalize(text) : null;
}

// The log is untrusted text. Its path is checked by text alone against the configured CARGO_TARGET_DIR and the checkout `root`
// (whole path parts, case ignored on Windows) before any filesystem call, then realpath'd and checked again for links that lead out.
// <cwd>/target stands in under the same checks.
export function targetDirOf(log, { cwd, root = cwd, env = process.env, platform = process.platform, realpath = realpathSync.native }) {
  const p = pathsOf(platform);
  const realOf = (dir) => { try { return realpath(dir); } catch { return null; } };
  const inside = (dir, outer) => { const rel = p.relative(outer, dir); return rel === '' || (rel.split(/[\\/]/)[0] !== '..' && !p.isAbsolute(rel)); };
  const configuredText = env.CARGO_TARGET_DIR ? p.resolve(cwd, env.CARGO_TARGET_DIR) : null;
  const configuredReal = configuredText && realOf(configuredText);
  const rootTexts = [p.resolve(root), realOf(root)].filter(Boolean);
  const configured = [configuredText, configuredReal].filter(Boolean);
  const allowed = (dir) => configured.some((c) => p.relative(c, dir) === '') || rootTexts.some((r) => inside(dir, r));
  const accepted = (text) => {
    if (!text || !allowed(text)) return null;
    const real = realOf(text);
    return real && allowed(real) ? real : null;
  };
  const out = String(log).match(LINKER_OUT);
  const fromLog = out ? accepted(logPath(out[1], platform)) : null;
  return fromLog || configuredReal || accepted(p.join(cwd, 'target')) || null;
}
