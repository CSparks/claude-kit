// data-sync.mjs — level a data-repo checkout with its remote and push (two machines write one repo).
//   syncPush(dataRoot) -> { ok, rebased?, kind?, files?, error? }; kind: fetch|conflict|blocked|push|merge-commit|unsupported
// Local commits are replayed onto the fetched tip with `git merge-tree`; the tree and index stay untouched until the
// replay ends, then `git reset --keep` moves the branch and refuses on an overlap with an uncommitted edit.
// A conflict in an append-only *.jsonl is the union of both sides' lines; any other conflict stops with file names.

import { spawnSync } from 'node:child_process';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { GIT_MAX_BUFFER } from '../../lib/exec.mjs';

const MAX_PUSH_ATTEMPTS = 3;
const MAX_REPLAYS = 3;
const APPEND_ONLY = /\.jsonl$/;
const CONFLICT_ENTRY = /^(?<mode>\d+) (?<oid>[0-9a-f]+) (?<stage>[123])\t(?<path>.+)$/;
const OURS = '2';
const THEIRS = '3';
const RECORD_END = '\x01';
const FIELD_SEP = '\x00';
const MERGE_TREE_CONFLICT = 1;
const SHORT_SHA = 8;

function run(args, cwd, { env, input } = {}) {
  const r = spawnSync('git', args, {
    cwd, input, encoding: 'utf8', windowsHide: true, maxBuffer: GIT_MAX_BUFFER,
    env: env ? { ...process.env, ...env } : process.env,
  });
  return { code: r.status ?? 1, out: r.stdout || '', err: (r.stderr || r.error?.message || '').trim() };
}

export function unionLines(ours, theirs) {
  const result = ours.split('\n');
  if (result[result.length - 1] === '') result.pop();
  const seen = new Set(result);
  for (const line of theirs.split('\n')) {
    if (line === '' || seen.has(line)) continue;
    seen.add(line);
    result.push(line);
  }
  return `${result.join('\n')}\n`;
}

function upstreamOf(dataRoot) {
  const named = run(['rev-parse', '--abbrev-ref', '--symbolic-full-name', '@{u}'], dataRoot);
  if (named.code === 0 && named.out.trim()) return named.out.trim();
  return `origin/${run(['rev-parse', '--abbrev-ref', 'HEAD'], dataRoot).out.trim()}`;
}

export function aheadCount(dataRoot) {
  const r = run(['rev-list', '--count', `${upstreamOf(dataRoot)}..HEAD`], dataRoot);
  return r.code === 0 ? Number(r.out) : 0;
}

function conflictEntries(outLines) {
  const byPath = new Map();
  for (const line of outLines) {
    const g = CONFLICT_ENTRY.exec(line)?.groups;
    if (g) byPath.set(g.path, { ...byPath.get(g.path), [g.stage]: { mode: g.mode, oid: g.oid } });
  }
  return byPath;
}

function resolveConflicts(dataRoot, treeOid, outLines) {
  const byPath = conflictEntries(outLines);
  const paths = [...byPath.keys()];
  const stuck = paths.filter((p) => !APPEND_ONLY.test(p) || !byPath.get(p)[OURS] || !byPath.get(p)[THEIRS]);
  if (stuck.length) return { files: stuck };
  const dir = mkdtempSync(join(tmpdir(), 'kit-sync-idx-'));
  try {
    const env = { GIT_INDEX_FILE: join(dir, 'index') };
    run(['read-tree', treeOid], dataRoot, { env });
    for (const p of paths) {
      const sides = byPath.get(p);
      const blob = (side) => run(['cat-file', 'blob', side.oid], dataRoot).out;
      const merged = unionLines(blob(sides[OURS]), blob(sides[THEIRS]));
      const oid = run(['hash-object', '-w', '--stdin'], dataRoot, { input: merged }).out.trim();
      run(['update-index', '--add', '--cacheinfo', `${sides[OURS].mode},${oid},${p}`], dataRoot, { env });
    }
    const tree = run(['write-tree'], dataRoot, { env });
    return tree.code === 0 ? { tree: tree.out.trim() } : { files: paths };
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

function localCommits(dataRoot, base, head) {
  const fmt = `${['%H', '%an', '%ae', '%aI', '%B'].join('%x00')}%x01`;
  const log = run(['log', '--reverse', `--format=${fmt}`, `${base}..${head}`], dataRoot).out;
  return log.split(RECORD_END).map((r) => r.replace(/^\n/, '')).filter(Boolean).map((r) => {
    const [sha, name, email, date, ...body] = r.split(FIELD_SEP);
    return { sha, name, email, date, message: body.join(FIELD_SEP) };
  });
}

function replay(dataRoot, upstream, head) {
  if (run(['rev-list', '--merges', '--count', `${upstream}..${head}`], dataRoot).out.trim() !== '0') {
    return { ok: false, kind: 'merge-commit', error: 'the local history holds a merge commit; replaying it needs a person' };
  }
  const base = run(['merge-base', head, upstream], dataRoot).out.trim();
  let tip = run(['rev-parse', upstream], dataRoot).out.trim();
  for (const c of localCommits(dataRoot, base, head)) {
    const merged = run(['merge-tree', '--write-tree', '--no-messages', `--merge-base=${c.sha}^`, tip, c.sha], dataRoot);
    const outLines = merged.out.split('\n');
    let tree = outLines[0].trim();
    if (merged.code === MERGE_TREE_CONFLICT) {
      const fixed = resolveConflicts(dataRoot, tree, outLines.slice(1));
      if (fixed.files) {
        return { ok: false, kind: 'conflict', files: fixed.files, error: `commit ${c.sha.slice(0, SHORT_SHA)} (${c.message.split('\n')[0]}) conflicts with the remote` };
      }
      tree = fixed.tree;
    } else if (merged.code !== 0) {
      return { ok: false, kind: 'unsupported', error: `git merge-tree failed: ${merged.err}` };
    }
    if (tree === run(['rev-parse', `${tip}^{tree}`], dataRoot).out.trim()) continue;
    const env = { GIT_AUTHOR_NAME: c.name, GIT_AUTHOR_EMAIL: c.email, GIT_AUTHOR_DATE: c.date };
    const made = run(['commit-tree', tree, '-p', tip, '-F', '-'], dataRoot, { env, input: c.message });
    if (made.code !== 0) return { ok: false, kind: 'unsupported', error: `git commit-tree failed: ${made.err}` };
    tip = made.out.trim();
  }
  return { ok: true, tip };
}

const headOf = (dataRoot) => run(['rev-parse', 'HEAD'], dataRoot).out.trim();

// A commit another session lands during the replay would be dropped by the reset, so the replay runs again from the new head.
export function rebaseOntoUpstream(dataRoot, upstream, { afterReplay = () => {} } = {}) {
  for (let attempt = 0; attempt < MAX_REPLAYS; attempt++) {
    const head = headOf(dataRoot);
    const replayed = replay(dataRoot, upstream, head);
    if (!replayed.ok) return replayed;
    afterReplay();
    if (headOf(dataRoot) !== head) continue;
    const moved = run(['reset', '--keep', replayed.tip], dataRoot);
    if (moved.code !== 0) return { ok: false, kind: 'blocked', error: `an incoming file overlaps an uncommitted edit: ${moved.err}` };
    return { ok: true };
  }
  return { ok: false, kind: 'blocked', error: 'the local branch kept moving during the replay (another session is committing)' };
}

export function syncPush(dataRoot) {
  let rebased = false;
  for (let attempt = 0; attempt < MAX_PUSH_ATTEMPTS; attempt++) {
    const upstream = upstreamOf(dataRoot);
    const remote = upstream.split('/')[0];
    const branch = upstream.slice(remote.length + 1);
    const fetched = run(['fetch', remote], dataRoot);
    if (fetched.code !== 0) return { ok: false, kind: 'fetch', error: fetched.err };
    if (Number(run(['rev-list', '--count', `HEAD..${upstream}`], dataRoot).out) > 0) {
      const result = rebaseOntoUpstream(dataRoot, upstream);
      if (!result.ok) return result;
      rebased = true;
    }
    const pushed = run(['push', remote, `HEAD:${branch}`], dataRoot);
    if (pushed.code === 0) return { ok: true, rebased };
    if (attempt === MAX_PUSH_ATTEMPTS - 1) return { ok: false, kind: 'push', error: pushed.err };
  }
  return { ok: false, kind: 'push', error: 'push did not complete' };
}
