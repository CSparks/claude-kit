// q-rev-git.mjs — read-only git access for `q code --rev` and `q lines --rev` (KIT-T1834): resolve a revision, list its tree and
// read blobs without a checkout, an index write or a working-copy change. Every call is one `git` process with an argument array.
//
//   repoTop(dir) -> the work-tree top containing dir (the nearest existing parent when dir is gone), or null
//   resolveRev(top, rev) -> the commit sha `rev` names, or null (a rev that starts with a dash is refused)
//   listTree(top, sha, specs) -> [{ rel, size }] files of the commit; `specs` are literal repo-relative files or directories ([] = all)
//   readBlobs(top, sha, rels) -> Map rel -> Buffer (a path the commit lacks is absent)

import { spawnSync } from 'node:child_process';
import { existsSync } from 'node:fs';
import { dirname } from 'node:path';

const GIT_BUFFER = 1 << 29;
const TREE_ENTRY = /^\d+ (\w+) [0-9a-f]+ +(-|\d+)$/;

const git = (cwd, args, input) => spawnSync('git', ['-C', cwd, ...args], { input, maxBuffer: GIT_BUFFER, windowsHide: true });

export function repoTop(dir) {
  let at = dir;
  while (!existsSync(at) && dirname(at) !== at) at = dirname(at);
  const r = git(at, ['rev-parse', '--show-toplevel']);
  return r.status === 0 ? String(r.stdout).trim().replace(/\\/g, '/') : null;
}

export function resolveRev(top, rev) {
  if (!rev || String(rev).startsWith('-')) return null;
  const r = git(top, ['rev-parse', '--verify', '--quiet', `${rev}^{commit}`]);
  return r.status === 0 ? String(r.stdout).trim() : null;
}

export function listTree(top, sha, specs = []) {
  const literal = specs.map((s) => s.replace(/\/+$/, '')).filter(Boolean);
  const r = git(top, ['ls-tree', '-r', '-l', '-z', sha, ...(literal.length ? ['--', ...literal] : [])]);
  if (r.status !== 0) return [];
  return String(r.stdout).split('\0').filter(Boolean).flatMap((entry) => {
    const tab = entry.indexOf('\t');
    const m = TREE_ENTRY.exec(entry.slice(0, tab));
    return m && m[1] === 'blob' ? [{ rel: entry.slice(tab + 1), size: Number(m[2]) }] : [];
  });
}

export function readBlobs(top, sha, rels) {
  const found = new Map();
  const wanted = rels.filter((rel) => !rel.includes('\n'));
  if (!wanted.length) return found;
  const r = git(top, ['cat-file', '--batch'], wanted.map((rel) => `${sha}:${rel}\n`).join(''));
  if (r.status !== 0) return found;
  const buf = r.stdout;
  let at = 0;
  for (const rel of wanted) {
    const eol = buf.indexOf(0x0a, at);
    if (eol < 0) break;
    const header = buf.subarray(at, eol).toString('utf8').split(' ');
    at = eol + 1;
    if (header[1] !== 'blob') continue;
    const size = Number(header[2]);
    found.set(rel, buf.subarray(at, at + size));
    at += size + 1;
  }
  return found;
}
