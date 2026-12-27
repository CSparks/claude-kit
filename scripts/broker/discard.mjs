// discard.mjs — delete a record of the shared queue folder. Every waiting build deletes the records of ended processes, and
// Windows refuses the delete of a file another one is deleting or holds open (KIT-T2464). Such a file is gone in a moment.
//
//   discard(path) -> true once the file is gone, false when it still could not be deleted; never throws

import { rmSync } from 'node:fs';

const TRIES = 5;
const PAUSE_MS = 20;
const pause = () => Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, PAUSE_MS);

export function discard(path) {
  for (let left = TRIES; left > 0; left -= 1) {
    try { rmSync(path, { force: true }); return true; } catch { if (left > 1) pause(); }
  }
  return false;
}
