// manifest.mjs — the backup manifest that vouches for the files land-patch lands (KIT-T2069). A framework backup folder holds a
// `manifest.txt` of `sha256sum` lines (`<64 hex> *./<path relative to the manifest folder>`); a file lands only when it has an
// entry and its bytes hash to it.
//
//   findManifest(file) -> { dir, entries } | null    the nearest manifest.txt above `file` (MANIFEST_DEPTH folders at most)
//   verifyFile(manifest, file) -> '' | problem       '' when the file has an entry and hashes to it
//   entryKey(manifest, file) -> './<relative path>'  the name a manifest line would give the file

import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { dirname, join, relative } from 'node:path';

export const MANIFEST_NAME = 'manifest.txt';
export const MANIFEST_DEPTH = 4;
const LINE = /^([0-9a-f]{64}) [ *](.+?)\r?$/;
const DOT_SLASH = /^\.\//;

export const sha256 = (bytes) => createHash('sha256').update(bytes).digest('hex');
const slashed = (p) => String(p).replace(/\\/g, '/');

function parse(text) {
  const entries = new Map();
  for (const line of text.split('\n')) {
    const found = LINE.exec(line);
    if (!found) continue;
    const key = `./${slashed(found[2]).replace(DOT_SLASH, '')}`;
    if (entries.has(key) && entries.get(key) !== found[1]) entries.set(key, '');
    else entries.set(key, found[1]);
  }
  return entries;
}

export function findManifest(file) {
  let dir = dirname(file);
  for (let depth = 0; depth < MANIFEST_DEPTH; depth++, dir = dirname(dir)) {
    try {
      return { dir, entries: parse(readFileSync(join(dir, MANIFEST_NAME), 'utf8')) };
    } catch { /* no manifest in this folder: look one up */ }
    if (dirname(dir) === dir) break;
  }
  return null;
}

export const entryKey = (manifest, file) => `./${slashed(relative(manifest.dir, file))}`;

export function verifyFile(manifest, file) {
  const key = entryKey(manifest, file);
  if (key.startsWith('./..')) return `${file} is outside the backup folder ${manifest.dir}`;
  const expected = manifest.entries.get(key);
  if (expected === undefined) return `${key} has no entry in ${join(manifest.dir, MANIFEST_NAME)}`;
  if (expected === '') return `${key} has two different entries in ${join(manifest.dir, MANIFEST_NAME)}`;
  let actual;
  try { actual = sha256(readFileSync(file)); } catch (e) { return `${key} cannot be read: ${e.message}`; }
  return actual === expected ? '' : `${key} sha256 ${actual} does not match the manifest's ${expected}`;
}
