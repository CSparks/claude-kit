// q-scan-path.mjs — `q code <text> --path <p>` where <p> exists on disk but the index holds no file at or under it
// (a gitignored log, build output, a file type the index skips): <p> is scanned on demand as `--dir` does
// (q-scan-dir), and answer paths stay relative to the repo root (KIT-T1563).
//
// A `--dir` answered from a checkout's index (q-dir-target) falls back here the same way when the index holds no
// file at or under it (an untracked .patch, KIT-T1642); its answer paths stay absolute, as every --dir answer is.
//
//   scanPathRows(abs, root, search) -> rows; search(index) answers the query over the scanned index.
//     root: answer paths are made relative to it; '' keeps them absolute.
//     A hit answers as the index would; an empty or cut-short scan carries the scan summary, marked `scanned`.

import { resolve } from 'node:path';
import { dirIndex, scanSummary } from './q-scan-dir.mjs';

const posix = (p) => p.replace(/\\/g, '/');

export async function scanPathRows(abs, root, search) {
  const scanned = dirIndex(abs);
  const base = root ? `${posix(resolve(root))}/` : null;
  const hits = (await search(scanned)).filter((r) => r.loc).map((r) => (base && r.loc.startsWith(base) ? { ...r, loc: r.loc.slice(base.length) } : r));
  const note = { loc: '', text: scanSummary(abs, scanned), scanned: true };
  return hits.length && !scanned.truncated ? hits : [...hits, note];
}
