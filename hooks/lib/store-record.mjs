// store-record.mjs — the work store's verbs record what they write, so the check of shell calls knows a verb's write from
// the file itself (rust/crates/kit-store/src/store_writes.rs reads the records).
//
// Importing it in a process whose script is one of the VERBS of this kit wraps node:fs: every write, move and removal of a
// file under `.ai/` appends its size and time before and after, and the hash of what it left. Any other process is left
// alone, so no other script's write is ever accounted for. A record that cannot be written only means the change is named.
import fs from 'node:fs';
import { syncBuiltinESMExports } from 'node:module';
import { createHash } from 'node:crypto';
import { basename, dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { privateStateDir } from './turn-state.mjs';

const FILE = 'store-writes.jsonl';
const VERBS = ['scripts/t.mjs', 'scripts/cap.mjs', 'scripts/rem.mjs', 'scripts/index-tickets.mjs', 'hooks/commit-stamp.mjs', 'hooks/legacy/commit-stamp.mjs'];
const KEPT_MS = 60 * 60 * 1000;
const MAX_BYTES = 1 << 20;

const { writeFileSync, appendFileSync, renameSync, unlinkSync, rmSync, copyFileSync, statSync, readFileSync, realpathSync } = fs;
const folded = (path) => (process.platform === 'win32' ? path.toLowerCase() : path);

function isVerb() {
  try {
    const entry = folded(realpathSync.native(process.argv[1]));
    const kit = realpathSync.native(fileURLToPath(new URL('../../', import.meta.url)));
    return VERBS.some((verb) => folded(join(kit, verb)) === entry);
  } catch { return false; }
}

const guarded = (path) => typeof path !== 'number' && /[\\/]\.ai[\\/]/.test(resolve(String(path)));

function stamp(path) {
  try {
    const stat = statSync(path, { bigint: true });
    return stat.isFile() ? [Number(stat.size), String(stat.mtimeNs)] : null;
  } catch { return null; }
}

function key(path) {
  let folder = dirname(path);
  try { folder = realpathSync.native(folder); } catch { /* a folder that is gone keeps its name */ }
  return folded(join(folder, basename(path)).replace(/\\/g, '/'));
}

// 0 for a line that is no record, so a cut one is dropped with the old ones.
function timeOf(line) {
  try { return JSON.parse(line).t ?? 0; } catch { return 0; }
}

function record(path, before) {
  const after = stamp(path);
  if (!before && !after) return;
  try {
    const dir = privateStateDir(true);
    if (!dir) return;
    const file = join(dir, FILE);
    if ((stamp(file)?.[0] ?? 0) > MAX_BYTES) {
      const since = Date.now() - KEPT_MS;
      writeFileSync(file, readFileSync(file, 'utf8').split('\n').filter((line) => timeOf(line) >= since).map((line) => `${line}\n`).join(''));
    }
    const h = after ? createHash('sha1').update(readFileSync(path)).digest('hex') : null;
    appendFileSync(file, `${JSON.stringify({ p: key(path), b: before, a: after, h, t: Date.now() })}\n`);
  } catch { /* the change is named */ }
}

// `call` with every path of `paths` under the store recorded around it.
function recorded(call, paths, args) {
  const held = paths.filter(guarded).map((path) => [resolve(String(path)), null]);
  for (const one of held) one[1] = stamp(one[0]);
  const result = call(...args);
  for (const [path, before] of held) record(path, before);
  return result;
}

if (isVerb()) {
  fs.writeFileSync = (...args) => recorded(writeFileSync, [args[0]], args);
  fs.appendFileSync = (...args) => recorded(appendFileSync, [args[0]], args);
  fs.unlinkSync = (...args) => recorded(unlinkSync, [args[0]], args);
  fs.rmSync = (...args) => recorded(rmSync, [args[0]], args);
  fs.renameSync = (...args) => recorded(renameSync, [args[0], args[1]], args);
  fs.copyFileSync = (...args) => recorded(copyFileSync, [args[1]], args);
  syncBuiltinESMExports();
}
