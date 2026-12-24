// last-use.mjs — when cargo last used a compiled unit (KIT-T2267).
//
// Every build, a no-op one included, reads `.fingerprint/<package>-<hash>/<unit>` of each unit it uses and of no other (measured,
// cargo 1.97), so that file's access time is the last use. On a drive without access times a unit was used when a dependent was built.
//
//   accessTimesWork(dir)  -> null when it could not be tried, true when reading a file on `dir`'s drive moves its access time (writes and removes a scratch file;
//                            `dir` keeps its own modification time, which says when it was last built into)
//   dependencyUse(units)  -> Map hash -> ms, the newest build of anything that depends on the unit, itself included; it reads the
//                            files, so it is only for drives whose access times are no evidence. units = [{ hash, dir, unitFile, builtMs }]

import { mkdtempSync, readFileSync, rmSync, statSync, utimesSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

const MS_PER_DAY = 24 * 60 * 60 * 1000;
const PROBE_WRITTEN_MS = MS_PER_DAY;
const PROBE_READ_MS = MS_PER_DAY / 2;
const MS_PER_MINUTE = 60 * 1000;
const HEX = 16;
const U64_BYTES = 8;
const DEPS = /"deps":\[((?:\[[^\]]*\],?)*)\]/;
const DEP_FINGERPRINT = /,(\d+)\]/g;

export function accessTimesWork(dir) {
  let scratch = null;
  let own = null;
  try {
    own = statSync(dir);
    scratch = mkdtempSync(join(dir, '.claude-kit-access-'));
    const file = join(scratch, 'probe');
    writeFileSync(file, 'x');
    // Read once after its last write already, as a unit in use is: a drive that notes only the first read after a write fails here.
    const now = Date.now();
    utimesSync(file, new Date(now - PROBE_READ_MS), new Date(now - PROBE_WRITTEN_MS));
    readFileSync(file);
    return statSync(file).atimeMs > now - MS_PER_MINUTE;
  } catch {
    return null;
  } finally {
    if (scratch) {
      rmSync(scratch, { recursive: true, force: true });
      utimesSync(dir, own.atime, own.mtime);
    }
  }
}

// Cargo writes a unit's fingerprint as the hex of its little-endian bytes and names it in a dependent's record as a decimal number.
const asHex = (decimal) => {
  const bytes = Buffer.alloc(U64_BYTES);
  bytes.writeBigUInt64LE(BigInt(decimal));
  return bytes.toString('hex');
};

const read = (file) => {
  try {
    return readFileSync(file, 'utf8');
  } catch {
    return '';
  }
};

export function dependencyUse(units) {
  const byFingerprint = new Map();
  const needed = new Map();
  for (const u of units) {
    const list = DEPS.exec(read(join(u.dir, `${u.unitFile}.json`)))?.[1] || '';
    byFingerprint.set(read(join(u.dir, u.unitFile)).trim().slice(0, HEX), u.hash);
    needed.set(u.hash, [...list.matchAll(DEP_FINGERPRINT)].map((m) => asHex(m[1])));
  }
  const use = new Map(units.map((u) => [u.hash, u.builtMs]));
  for (const { hash, builtMs } of [...units].sort((a, b) => b.builtMs - a.builtMs)) {
    const queue = [hash];
    for (const at of queue) {
      for (const dep of (needed.get(at) || []).map((f) => byFingerprint.get(f)).filter(Boolean)) {
        if (use.get(dep) >= builtMs) continue;
        use.set(dep, builtMs);
        queue.push(dep);
      }
    }
  }
  return use;
}
