// ui-sources — a fingerprint of the web UI's sources, kept beside its build so a build older than its sources is caught (KIT-T291).
// The built UI (ui/dist) is committed because the published runtime is a copy of committed files and serves it as is.
//
//   sourcesHash(uiDir)        -> sha1 over every source file's name and its text with line endings normalized
//   distHash(uiDir)           -> the hash the build recorded in dist/sources.sha, or ''
//   distIsStale(uiDir)        -> true when the recorded hash is missing or differs from the sources
//   writeDistHash(uiDir)      -> records the current hash (the build script calls it after `vite build`)

import { createHash } from 'node:crypto';
import { existsSync, readdirSync, readFileSync, statSync, writeFileSync } from 'node:fs';
import { join, relative } from 'node:path';

const HASH_FILE = 'sources.sha';
const SOURCE_DIRS = ['src'];
const SOURCE_FILES = ['index.html', 'package.json', 'vite.config.ts', 'tsconfig.json', 'tsconfig.app.json', 'tsconfig.node.json'];
const TEST_FILE = /\.test\.[cm]?[jt]s$/;

function filesUnder(dir) {
  return readdirSync(dir, { withFileTypes: true }).flatMap((entry) => (entry.isDirectory() ? filesUnder(join(dir, entry.name)) : [join(dir, entry.name)]));
}

export function sourcesHash(uiDir) {
  const files = [...SOURCE_DIRS.flatMap((d) => (existsSync(join(uiDir, d)) ? filesUnder(join(uiDir, d)) : [])), ...SOURCE_FILES.map((f) => join(uiDir, f)).filter(existsSync)]
    .filter((f) => statSync(f).isFile() && !TEST_FILE.test(f))
    .map((f) => relative(uiDir, f).replace(/\\/g, '/'))
    .sort();
  const hash = createHash('sha1');
  for (const name of files) hash.update(`${name}\n${readFileSync(join(uiDir, name), 'utf8').replace(/\r\n/g, '\n')}\n`);
  return hash.digest('hex');
}

export function distHash(uiDir) {
  try {
    return readFileSync(join(uiDir, 'dist', HASH_FILE), 'utf8').trim();
  } catch {
    return '';
  }
}

export const distIsStale = (uiDir) => distHash(uiDir) !== sourcesHash(uiDir);

export const writeDistHash = (uiDir) => writeFileSync(join(uiDir, 'dist', HASH_FILE), `${sourcesHash(uiDir)}\n`);
