// framework-drift/state.mjs — the work one framework checkout holds that origin/main does not (KIT-D202, KIT-D203), read with git
// only and --no-optional-locks, so no read refreshes an index another session is committing in. Every call goes through
// safe-git.mjs: the checkout may be a repository the census only found by name.
//
//   readDrift(path) -> { path, trackedEdits[], untracked[], localCommits[], stashes[{ ref, subject, atMs }], sinceMs, drifted, unverified? }
//     unverified: true (and no git run) when `.git` is not a directory or a gitdir file pointing inside the checkout's parent folder,
//                 or a config file git would read holds a key outside the allowlist (safe-git.mjs, repo-config-check.mjs)
//     sinceMs  the oldest of the edited files' modification times (the first AGE_SAMPLE_FILES are stat'ed), the local commits'
//              and the stashes' dates; null when none

import { statSync } from 'node:fs';
import { join } from 'node:path';
import { workingTree } from '../framework-pin/state.mjs';
import { safeGit, verifiedGitDir } from './safe-git.mjs';

const AGE_SAMPLE_FILES = 60;
const MS_PER_SECOND = 1000;
const lines = (text) => text.split('\n').map((l) => l.trimEnd()).filter(Boolean);

function stashes(path) {
  const rows = lines(safeGit(['--no-optional-locks', '-C', path, 'stash', 'list', '--format=%gd%x09%ct%x09%gs']));
  return rows.map((row) => { const [ref, at, subject] = row.split('\t'); return { ref, subject: subject || '', atMs: Number(at) * MS_PER_SECOND }; });
}

function commitTimes(path, count) {
  if (!count) return [];
  const rows = lines(safeGit(['--no-optional-locks', '-C', path, 'log', '--format=%ct', 'HEAD', '--branches', '--not', 'origin/main']));
  return rows.map((at) => Number(at) * MS_PER_SECOND);
}

function fileTimes(path, files) {
  return files.slice(0, AGE_SAMPLE_FILES).flatMap((rel) => { try { return [statSync(join(path, rel)).mtimeMs]; } catch { return []; } });
}

export function readDrift(path) {
  if (!verifiedGitDir(path)) return { path, trackedEdits: [], untracked: [], localCommits: [], stashes: [], sinceMs: null, drifted: false, unverified: true };
  const tree = workingTree(path, safeGit);
  const stash = stashes(path);
  const times = [...fileTimes(path, [...tree.trackedEdits, ...tree.untracked]), ...commitTimes(path, tree.localCommits.length), ...stash.map((s) => s.atMs)];
  const finite = times.filter(Number.isFinite);
  return {
    path,
    trackedEdits: tree.trackedEdits,
    untracked: tree.untracked,
    localCommits: tree.localCommits,
    stashes: stash,
    sinceMs: finite.length ? Math.min(...finite) : null,
    drifted: Boolean(tree.trackedEdits.length || tree.untracked.length || tree.localCommits.length || stash.length),
  };
}
