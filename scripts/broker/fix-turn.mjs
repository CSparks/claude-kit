// fix-turn.mjs — while a crate is known not to compile, a writer waiting to edit exactly the file its first error names goes
// before the queued builds of that crate, also those that asked earlier: they could only fail on that file (KIT-D238). Every
// other edit keeps the order of KIT-D236 (write-window.mjs).
//
//   fixTurnWindow({ scope, writer?, now?, holds? }) -> the window of another writer's edit that has its turn before a build of
//     `scope`, or null
//
// The mark of a broken crate (hooks/lib/broken-crates.mjs) carries the file and the hash of its bytes at the failure. A file
// changed since is no longer the known break and gives no turn. One break has one turn of FIX_TURN_S, counted from the first
// reading at which no build refuses that edit: a running build is waited for, never stopped. Asking again renews nothing. An
// edit that cures nothing leaves other bytes, so the next failed build marks a new break. The start of each turn is a file
// under the build-slot directory's `fix-turns/`.

import { createHash } from 'node:crypto';
import { mkdirSync, readFileSync, readdirSync, statSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { buildHoldConflict } from '../../hooks/lib/build-write-hold.mjs';
import { fileHash, readBroken } from '../../hooks/lib/broken-crates.mjs';
import { slotDir } from './build-slot-dir.mjs';
import { liveHolds } from './build-slot-store.mjs';
import { discard } from './discard.mjs';
import { blockingWindows } from './write-window.mjs';

export const FIX_TURN_S = 90;
const FIX_TURN_MS = FIX_TURN_S * 1000;
const KEPT_MS = 24 * 60 * 60 * 1000;

const turnsDir = () => join(slotDir(), 'fix-turns');
const sameFile = (a, b) => a.toLowerCase() === b.toLowerCase();
const turnPath = (m) => join(turnsDir(), createHash('sha1').update([m.crate, m.since, m.file, m.hash].join('|')).digest('hex'));

function dropOldTurns() {
  for (const name of readdirSync(turnsDir())) {
    const path = join(turnsDir(), name);
    try { if (Date.now() - statSync(path).mtimeMs > KEPT_MS) discard(path); } catch { /* another process dropped it */ }
  }
}

// When the turn of this break began: written once by whichever process sees the file free first.
function turnBegan(mark, now) {
  const path = turnPath(mark);
  try {
    mkdirSync(turnsDir(), { recursive: true });
    writeFileSync(path, String(now), { flag: 'wx' });
    dropOldTurns();
    return now;
  } catch {
    return Number(readFileSync(path, 'utf8')) || now;
  }
}

function hasTurn(mark, fixer, now, holds) {
  let began;
  try { began = Number(readFileSync(turnPath(mark), 'utf8')); } catch {
    if (buildHoldConflict({ file: mark.file, writer: fixer, holds: holds() })) return true;
    began = turnBegan(mark, now);
  }
  return now - began < FIX_TURN_MS;
}

export function fixTurnWindow({ scope, writer = '', now = Date.now(), holds = liveHolds }) {
  if (!Array.isArray(scope)) return null;
  const waiting = blockingWindows({ scope, writer, now });
  if (!waiting.length) return null;
  const marks = readBroken(now).filter((m) => m.file && m.hash);
  return waiting.find((w) => marks.some((m) => sameFile(m.file, w.file) && fileHash(m.file) === m.hash && hasTurn(m, w.writer, now, holds))) || null;
}
