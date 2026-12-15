// A file whose bytes equal a blob a commit recorded for that very path authors nothing: `git checkout <rev> -- <path>`
// and `git restore --source=<rev>` put committed content back (KIT-T1337). Commits are the ones HEAD, a branch, a tag or
// a remote ref reach; a stash or any other unreachable object counts for nothing. Blob ids are computed here from the
// file's bytes (as-is and with CRLF read as LF), so no clean filter runs; any git failure means "not in history".
//
//   committedPathContent(root, rels, readBytes) -> Set of the paths in `rels` whose bytes some reachable commit holds at that path
//     readBytes(rel) -> [Buffer] the byte variants to try, the first being the bytes on disk
//   blobId(bytes) -> the id git gives a blob of those bytes
//   variants(root, rel, maxBytes) -> [Buffer] the file as on disk, with CRLF read as LF, and with LF written as CRLF; [] when unreadable or over maxBytes (1 MiB by default)
//   byteVariants(raw) -> [Buffer] the same three readings of bytes already in hand
//   headBlobs(root, rels, rev) -> Map of path -> blob id for the regular files of `rels` that `rev` (HEAD by default) records

import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { gitTry } from './exec.mjs';

const CHUNK = 100;
const LOG_BUFFER_BYTES = 256 * 1024 * 1024;
const HASH_MAX_BYTES = 1 << 20;
const REGULAR_FILE_MODE = /^100(?:644|755)$/;
const RAW_META = /^:\d+ \d+ [0-9a-f]+ ([0-9a-f]+) \S+$/;
const ABSENT_BLOB = /^0+$/;
const REACHABLE = ['HEAD', '--branches', '--tags', '--remotes'];

export const blobId = (bytes) => createHash('sha1').update(`blob ${bytes.length}\0`).update(bytes).digest('hex');

export function byteVariants(raw) {
  const lf = raw.toString('utf8').replace(/\r\n/g, '\n');
  return [raw, Buffer.from(lf), Buffer.from(lf.replace(/\n/g, '\r\n'))];
}

export function variants(root, rel, maxBytes = HASH_MAX_BYTES) {
  try {
    const path = join(root, rel);
    if (statSync(path).size > maxBytes) return [];
    return byteVariants(readFileSync(path));
  } catch {
    return [];
  }
}

export function headBlobs(root, rels, rev = 'HEAD') {
  const blobs = new Map();
  for (let i = 0; i < rels.length; i += CHUNK) {
    const listing = gitTry(['ls-tree', '-z', rev, '--', ...rels.slice(i, i + CHUNK)], root);
    if (!listing.ok) continue;
    for (const entry of listing.out.split('\0').filter(Boolean)) {
      const [meta, path] = entry.split('\t');
      const [mode, type, id] = meta.split(' ');
      if (type === 'blob' && REGULAR_FILE_MODE.test(mode)) blobs.set(path, id);
    }
  }
  return blobs;
}

// Every blob id some reachable commit recorded at each of the paths, from `git log --raw -z` (renames off, merges diffed per parent).
function recordedBlobs(root, rels) {
  const log = execFileSync('git', ['--literal-pathspecs', 'log', ...REACHABLE, '--no-renames', '-m', '--format=', '--raw', '--no-abbrev', '-z', '--', ...rels], {
    cwd: root, encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'], windowsHide: true, maxBuffer: LOG_BUFFER_BYTES,
  });
  const parts = log.split('\0');
  const blobs = new Map();
  for (let i = 0; i + 1 < parts.length; i++) {
    const meta = RAW_META.exec(parts[i].replace(/^\n+/, ''));
    if (!meta) continue;
    if (!ABSENT_BLOB.test(meta[1])) blobs.set(parts[i + 1], (blobs.get(parts[i + 1]) || new Set()).add(meta[1]));
    i += 1;
  }
  return blobs;
}

export function committedPathContent(root, rels, readBytes) {
  const found = new Set();
  const wanted = rels.map((rel) => [rel, readBytes(rel).slice(0, 2).map(blobId)]).filter(([, ids]) => ids.length);
  for (let i = 0; i < wanted.length; i += CHUNK) {
    const chunk = wanted.slice(i, i + CHUNK);
    try {
      const recorded = recordedBlobs(root, chunk.map(([rel]) => rel));
      for (const [rel, ids] of chunk) if (ids.some((id) => recorded.get(rel)?.has(id))) found.add(rel);
    } catch {
      /* git cannot answer: nothing in this chunk is proven committed */
    }
  }
  return found;
}
