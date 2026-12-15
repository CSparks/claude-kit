// Report-only provenance check of the source files a commit carries (KIT-T1954). A file is accounted for when its staged
// bytes (as they are, with LF or with CRLF endings) are what an accepted-writes entry recorded for the path, a blob a
// reachable commit holds at the path, the same two for the source of a staged rename, or, during a merge, the path's blob
// in git's own merge of HEAD and MERGE_HEAD. What is left is logged as what the check WOULD refuse; nothing is refused.
//
//   logStagedProvenance({ root, paths, fromWorktree, session }) -> append one record for the judged files of `paths`;
//     fromWorktree(rel) is true when the commit takes `rel` from the working tree. Never throws, never prints.
//   provenanceCounts(root) -> { commits, reasons: { <reason>: distinct path+content count }, refused: [{ path, reason, blob }] }
//   PROVENANCE_SLOT        -> the turn-state record slot the log lives in
//
// Reasons: `unrecorded` = no rule accounts for the bytes; `index-differs` = the same, and the staged bytes are not what
// the working tree holds.

import { execFileSync, spawnSync } from 'node:child_process';
import { pathExcluded } from './exclusions.mjs';
import { gitTry } from './exec.mjs';
import { blobId, byteVariants, committedPathContent, headBlobs, variants } from './history-blobs.mjs';
import { isSourcePath } from './source-path.mjs';
import { hashOf, stagedRenames } from './tool-writes.mjs';
import { toolWriteHashes } from './tool-write-ledger.mjs';
import { appendTurnRecord, readTurnRecords } from './turn-state.mjs';

export const PROVENANCE_SLOT = 'staged-provenance';
const MAX_BYTES = 1 << 20;
const REGULAR_ENTRY = /^100(?:644|755) ([0-9a-f]+) 0\t([\s\S]+)$/;
const CONFLICT_STATUS = 1;
// Paths per git call, under the Windows command-line limit.
const CHUNK = 100;
// History is searched for the first two readings given, so a third one (mixed endings) takes a second pass.
const HISTORY_READINGS = 2;

function indexIds(root, rels) {
  const ids = new Map();
  for (let i = 0; i < rels.length; i += CHUNK) {
    const listing = gitTry(['--literal-pathspecs', 'ls-files', '-s', '-z', '--', ...rels.slice(i, i + CHUNK)], root);
    if (!listing.ok) continue;
    for (const entry of listing.out.split('\0')) {
      const match = REGULAR_ENTRY.exec(entry);
      if (match) ids.set(match[2], match[1]);
    }
  }
  return ids;
}

function indexBytes(root, id) {
  try {
    return execFileSync('git', ['cat-file', 'blob', id], { cwd: root, maxBuffer: MAX_BYTES, stdio: ['ignore', 'pipe', 'ignore'], windowsHide: true });
  } catch {
    return null;
  }
}

// One judged file: its path, the distinct readings of the bytes the commit takes, and whether the index differs from disk.
// null for a deletion, a non-regular file or a file over the size cap.
function judgedFile(root, rel, id, fromWorktree) {
  const disk = variants(root, rel, MAX_BYTES);
  const onDisk = fromWorktree || (id && disk.slice(0, HISTORY_READINGS).map(blobId).includes(id));
  let readings = disk;
  if (!onDisk) {
    const staged = id && indexBytes(root, id);
    if (!staged) return null;
    readings = byteVariants(staged);
  }
  if (!readings.length) return null;
  const distinct = [...new Map(readings.map((b) => [blobId(b), b])).values()];
  return { rel, readings: distinct, indexDiffers: !onDisk };
}

function inHistory(root, files, pathOf) {
  const found = new Set();
  for (const pass of [(r) => r.slice(0, HISTORY_READINGS), (r) => r.slice(HISTORY_READINGS)]) {
    const byPath = new Map(files.filter((f) => !found.has(f.rel)).map((f) => [pathOf(f), f]));
    const held = committedPathContent(root, [...byPath.keys()], (path) => pass(byPath.get(path).readings));
    for (const path of held) found.add(byPath.get(path).rel);
  }
  return found;
}

function mergedBlobs(root, rels) {
  if (!gitTry(['rev-parse', '-q', '--verify', 'MERGE_HEAD'], root).ok) return new Map();
  const merge = spawnSync('git', ['merge-tree', '--write-tree', 'HEAD', 'MERGE_HEAD'], { cwd: root, encoding: 'utf8', windowsHide: true });
  if (merge.status !== 0 && merge.status !== CONFLICT_STATUS) return new Map();
  return headBlobs(root, rels, merge.stdout.split('\n')[0]);
}

function unaccounted(root, files) {
  const ledger = toolWriteHashes(root);
  const recordedAt = (file, path) => file.readings.some((b) => ledger.get(path)?.has(hashOf(b)));
  let left = files.filter((f) => !recordedAt(f, f.rel));
  if (!left.length) return left;
  const committed = inHistory(root, left, (f) => f.rel);
  left = left.filter((f) => !committed.has(f.rel));
  if (!left.length) return left;
  const renames = stagedRenames(root);
  const renamed = left.filter((f) => renames.has(f.rel));
  const fromHistory = renamed.length ? inHistory(root, renamed, (f) => renames.get(f.rel)) : new Set();
  left = left.filter((f) => !fromHistory.has(f.rel) && !(renames.has(f.rel) && recordedAt(f, renames.get(f.rel))));
  if (!left.length) return left;
  const merged = mergedBlobs(root, left.map((f) => f.rel));
  return left.filter((f) => !f.readings.some((b) => blobId(b) === merged.get(f.rel)));
}

export function logStagedProvenance({ root, paths, fromWorktree, session = '' }) {
  try {
    const sources = paths.filter((rel) => isSourcePath(rel) && !pathExcluded(root, 'source-shell-write', rel));
    if (!sources.length) return;
    const ids = indexIds(root, sources);
    const files = sources.map((rel) => judgedFile(root, rel, ids.get(rel), fromWorktree(rel))).filter(Boolean);
    if (!files.length) return;
    const refused = unaccounted(root, files).map((f) => ({
      path: f.rel,
      reason: f.indexDiffers ? 'index-differs' : 'unrecorded',
      blob: blobId(f.readings[0]),
    }));
    appendTurnRecord(root, PROVENANCE_SLOT, { ts: Date.now(), session, judged: files.length, refused });
  } catch {
    /* a report that cannot be made is dropped: it never reaches the commit */
  }
}

export function provenanceCounts(root) {
  const records = readTurnRecords(root, PROVENANCE_SLOT);
  const distinct = new Map();
  for (const record of records) {
    for (const r of record.refused || []) distinct.set(`${r.path}\0${r.blob}\0${r.reason}`, r);
  }
  const refused = [...distinct.values()];
  const reasons = {};
  for (const { reason } of refused) reasons[reason] = (reasons[reason] || 0) + 1;
  return { commits: records.length, reasons, refused };
}
