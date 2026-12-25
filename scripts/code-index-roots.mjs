// code-index-roots.mjs — the folder an index stands for: its file key, whether that folder is
// temporary (never indexed to disk), and whether it is still there (KIT-T2308).
//
//   indexKey(root)            -> the index file name without `.db`
//   isTemporaryRoot(root)     -> under a system temp folder, or a kit verify folder
//   pathStatus(path)          -> { status: 'exists'|'gone'|'unknown', path }
//   resolveKey(key)           -> the same answer for a key that recorded no folder

import { readdirSync, realpathSync, statSync } from 'node:fs';
import { homedir, tmpdir } from 'node:os';
import { join, parse, sep } from 'node:path';

/** The `meta` key under which an index records the folder it stands for. */
export const ROOT_KEY = 'root';
const WINDOWS = process.platform === 'win32';
const TEMP_VARS = ['TEMP', 'TMP', 'TMPDIR'];
const VERIFY_DIR = /[\\/]\.(?:kit-)?verify-/;
const MISSING = new Set(['ENOENT', 'ENOTDIR']);

// The real path (8.3 short names and junctions resolved), lower-cased where the file system ignores case.
function canonical(path) {
  let p = String(path);
  try { p = realpathSync.native(p); } catch { /* not there: keep as given */ }
  return WINDOWS ? p.toLowerCase() : p;
}

const slug = (s) => s.replace(/[:\\/ ]/g, '-');

export const indexKey = (root) => slug(canonical(root)).replace(/^-+/, '') || 'root';

/** Every place this machine keeps temporary files, canonical; a drive or file system root is never one. */
export function temporaryDirs(env = process.env) {
  const named = [tmpdir(), ...TEMP_VARS.map((v) => env[v]), WINDOWS ? join(homedir(), 'AppData', 'Local', 'Temp') : '/tmp'];
  return [...new Set(named.filter(Boolean).map((d) => canonical(d).replace(/[\\/]+$/, '')))]
    .filter((d) => d && d !== canonical(parse(d).root).replace(/[\\/]+$/, ''));
}

export function isTemporaryRoot(root, temps = temporaryDirs()) {
  const real = canonical(root);
  return VERIFY_DIR.test(real) || temps.map(canonical).some((t) => real === t || real.startsWith(t + sep));
}

// 'gone' only when the drive answers and says the folder is not there; anything else is 'unknown'.
export function pathStatus(path) {
  try {
    statSync(path);
    return { status: 'exists', path };
  } catch (e) {
    if (!MISSING.has(e.code)) return { status: 'unknown', path };
    try { statSync(parse(path).root); } catch { return { status: 'unknown', path }; }
    return { status: 'gone', path };
  }
}

function namesOf(dir, listed) {
  if (!listed.has(dir)) {
    try { listed.set(dir, { names: readdirSync(dir) }); } catch (e) { listed.set(dir, { code: e.code }); }
  }
  return listed.get(dir);
}

// A key loses which `-` was a separator, so walk the real folders that spell its start.
function walkKey(dir, rest, listed) {
  const { names, code } = namesOf(dir, listed);
  if (!names) return { status: MISSING.has(code) ? 'gone' : 'unknown' };
  let answer = { status: 'gone' };
  for (const name of names) {
    const s = slug(WINDOWS ? name.toLowerCase() : name);
    if (rest !== s && !rest.startsWith(`${s}-`)) continue;
    const found = rest === s ? { status: 'exists', path: join(dir, name) } : walkKey(join(dir, name), rest.slice(s.length + 1), listed);
    if (found.status === 'exists') return found;
    if (found.status === 'unknown') answer = found;
  }
  return answer;
}

/** pathStatus for a key; `listed` is a Map that lets many keys share one listing of each folder. */
export function resolveKey(key, listed = new Map()) {
  if (!WINDOWS) return walkKey('/', key, listed);
  const m = /^([a-z])--(.*)$/.exec(key);
  if (!m) return { status: 'unknown' };
  const drive = `${m[1]}:\\`;
  try { statSync(drive); } catch { return { status: 'unknown' }; }
  return m[2] ? walkKey(drive, m[2], listed) : { status: 'exists', path: drive };
}
