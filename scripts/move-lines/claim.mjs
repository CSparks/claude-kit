// claim.mjs — whose a file's content is, judged by move-lines on the bytes it read (KIT-T2152). Content is claimable
// when committed (equal to HEAD) or accounted for by writes of this session alone: the accepted-writes ledger, or an
// earlier move of this session. Anything else, including a ledger that cannot be read, is nobody's.
//
//   claimants(path, bytes, session) -> ANY_WRITER | [writer id] | null   `bytes` null: the file does not exist
//   both(a, b) -> the claimants of content made from both
//   moveRecord(path, { read, wrote, by }) -> the record of one file (move-records.mjs); null outside a repository

import { relative } from 'node:path';
import { byteVariants, blobId, headBlobs } from '../../hooks/lib/history-blobs.mjs';
import { ANY_WRITER, sessionMoves } from '../../hooks/lib/move-records.mjs';
import { gitRootOfFile } from '../../hooks/lib/paths.mjs';
import { slashed } from '../../hooks/lib/source-path.mjs';
import { hashOf, sameWriterId, writersOf, writerSession } from '../../hooks/lib/tool-writes.mjs';
import { realTarget } from './guard.mjs';

function placeOf(path) {
  const root = realTarget(gitRootOfFile(path));
  return root ? { root, rel: slashed(relative(root, path)) } : null;
}

export function claimants(path, bytes, session) {
  if (bytes === null) return ANY_WRITER;
  const place = placeOf(path);
  if (!place) return null;
  const variants = byteVariants(bytes);
  const head = headBlobs(place.root, [place.rel]).get(place.rel);
  if (head && variants.slice(0, 2).map(blobId).includes(head)) return ANY_WRITER;
  if (!session) return null;
  const hash = hashOf(bytes);
  const moved = sessionMoves(session).filter((m) => m.root === place.root && m.rel === place.rel && m.wrote === hash).at(-1);
  if (moved) return moved.by;
  const writers = writersOf(place.root, place.rel, variants.map(hashOf));
  return writers.length && writers.every((w) => writerSession(w) === session) ? writers : null;
}

export function both(a, b) {
  if (a === ANY_WRITER) return b;
  if (b === ANY_WRITER) return a;
  const shared = a && b ? a.filter((w) => b.some((other) => sameWriterId(w, other))) : [];
  return shared.length ? shared : null;
}

export function moveRecord(path, { read, wrote, by }, now = Date.now()) {
  const place = placeOf(path);
  const hash = (bytes) => (bytes === null ? null : hashOf(bytes));
  return place ? { ts: now, ...place, from: hash(read), wrote: hash(wrote), by } : null;
}
