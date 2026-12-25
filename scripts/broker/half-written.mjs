// half-written.mjs — a record file read between its writer's create and its bytes (KIT-T2301). Such a file does not
// parse; while it is young it is left on disk, and an unreadable build hold counts as held.
//
//   stillBeingWritten(path, now?)  -> true when the file's mtime is within HALF_WRITTEN_MS of `now`
//   unreadableHold(name)           -> { name, unreadable: true }, the hold such a record stands for
//   describeUnreadable(hold)       -> the words a refusal or readout prints for it

import { statSync } from 'node:fs';

// A writer puts a whole record down in one write of a few kilobytes; this leaves room for a writer stalled on a loaded
// machine and bounds what a writer that died mid-write can hold up.
export const HALF_WRITTEN_MS = 10_000;

export function stillBeingWritten(path, now = Date.now()) {
  try { return Math.abs(now - statSync(path).mtimeMs) < HALF_WRITTEN_MS; } catch { return false; }
}

export const unreadableHold = (name) => ({ name, unreadable: true });

export const describeUnreadable = (hold) => `a hold record still being written (${hold.name})`;
