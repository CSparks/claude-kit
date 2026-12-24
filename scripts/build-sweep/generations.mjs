// generations.mjs — cargo's file names (KIT-T636). Cargo names an artifact <crate>-<hash>[.ext] and rustc an incremental folder
// <crate>-<hash>; every file of one compiled unit carries the same hash.
//
//   parseName(name, hashPattern) -> { crate, hash } | null

export const ARTIFACT_HASH = '[0-9a-f]{16}';
export const INCREMENTAL_HASH = '[0-9a-z]{8,14}';
const LIB_EXT = /^\.(rlib|rmeta|a|so|dylib)$/;
const LIB_PREFIX = 'lib';

export function parseName(name, hashPattern = ARTIFACT_HASH) {
  const m = new RegExp(`^(.+?)-(${hashPattern})([.].*)?$`).exec(name);
  if (!m) return null;
  const crate = m[1].startsWith(LIB_PREFIX) && LIB_EXT.test(m[3] || '') ? m[1].slice(LIB_PREFIX.length) : m[1];
  return { crate, hash: m[2] };
}
