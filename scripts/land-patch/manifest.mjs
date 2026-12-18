// manifest.mjs — the backup manifest that vouches for the files land-patch lands (KIT-T2069, KIT-T2075). A framework backup folder
// holds a `manifest.txt` of `sha256sum` lines (`<64 hex> *./<path relative to the manifest folder>`); a file lands only when it has
// an entry and its bytes hash to it. A manifest vouches only from where an agent does not write: under a kit-owned backup root,
// and old enough that no running session made it.
//
//   backupRoots() -> [path]    the roots: `backupRoots` of the machine registry (the default file, never an override), else the
//                              `framework-backups` folder beside the kit data root
//   trustedManifest(file, { roots, now }) -> { manifest } | { problem }
//     the nearest manifest.txt above `file` (MANIFEST_DEPTH folders at most) whose folder lies under a root, by real path, and
//     whose creation time is at least MANIFEST_MIN_AGE_MS before `now`
//   verifyBytes(manifest, file, bytes) -> '' | problem   '' when the file has an entry and `bytes` hash to it
//   entryKey(manifest, file) -> './<relative path>'      the name a manifest line would give the file

import { createHash } from 'node:crypto';
import { readFileSync, realpathSync, statSync } from 'node:fs';
import { homedir } from 'node:os';
import { dirname, join, relative } from 'node:path';
import { inside } from '../move-lines/guard.mjs';

export const MANIFEST_NAME = 'manifest.txt';
export const MANIFEST_DEPTH = 4;
const MS_PER_MINUTE = 60 * 1000;
export const MANIFEST_MIN_AGE_MS = 60 * MS_PER_MINUTE;
const BACKUPS_FOLDER = 'framework-backups';
const LINE = /^([0-9a-f]{64}) [ *](.+?)\r?$/;
const DOT_SLASH = /^\.\//;

export const sha256 = (bytes) => createHash('sha256').update(bytes).digest('hex');
const slashed = (p) => String(p).replace(/\\/g, '/');
const realOrNull = (p) => { try { return realpathSync.native(p); } catch { return null; } };

export function backupRoots() {
  try {
    const registry = JSON.parse(readFileSync(join(homedir(), '.claude', 'claude-kit-projects.json'), 'utf8'));
    if (Array.isArray(registry.backupRoots)) return registry.backupRoots.filter((r) => typeof r === 'string' && r);
    return registry.dataRoot ? [join(dirname(registry.dataRoot), BACKUPS_FOLDER)] : [];
  } catch { return []; }
}

function parse(text) {
  const entries = new Map();
  for (const line of text.split('\n')) {
    const found = LINE.exec(line);
    if (!found) continue;
    const key = `./${slashed(found[2]).replace(DOT_SLASH, '')}`;
    entries.set(key, entries.has(key) && entries.get(key) !== found[1] ? '' : found[1]);
  }
  return entries;
}

function nearestManifest(file) {
  let dir = dirname(file);
  for (let depth = 0; depth < MANIFEST_DEPTH; depth++, dir = dirname(dir)) {
    try {
      const path = join(dir, MANIFEST_NAME);
      return { dir, path, entries: parse(readFileSync(path, 'utf8')), stat: statSync(path) };
    } catch { /* no manifest in this folder: look one up */ }
    if (dirname(dir) === dir) break;
  }
  return null;
}

export function trustedManifest(file, { roots = backupRoots(), now = Date.now() } = {}) {
  const found = nearestManifest(file);
  if (!found) return { problem: `no ${MANIFEST_NAME} in ${file}'s folder or the ${MANIFEST_DEPTH - 1} above it: land-patch lands backups only` };
  const realDir = realOrNull(found.dir);
  const rootsReal = roots.map(realOrNull).filter(Boolean);
  if (!realDir || !rootsReal.some((root) => inside(root, realDir))) {
    return { problem: `${found.path} is not under a kit-owned backup root (${roots.join(', ') || 'none recorded'}): a manifest anywhere else vouches for nothing` };
  }
  const made = found.stat.birthtimeMs || found.stat.mtimeMs;
  if (now - made < MANIFEST_MIN_AGE_MS) return { problem: `${found.path} is less than ${MANIFEST_MIN_AGE_MS / MS_PER_MINUTE} minutes old: a manifest made by a running session vouches for nothing` };
  return { manifest: { dir: found.dir, entries: found.entries } };
}

export const entryKey = (manifest, file) => `./${slashed(relative(manifest.dir, file))}`;

export function verifyBytes(manifest, file, bytes) {
  const key = entryKey(manifest, file);
  if (key.startsWith('./..')) return `${file} is outside the backup folder ${manifest.dir}`;
  const expected = manifest.entries.get(key);
  if (expected === undefined) return `${key} has no entry in ${join(manifest.dir, MANIFEST_NAME)}`;
  if (expected === '') return `${key} has two different entries in ${join(manifest.dir, MANIFEST_NAME)}`;
  const actual = sha256(bytes);
  return actual === expected ? '' : `${key} sha256 ${actual} does not match the manifest's ${expected}`;
}
