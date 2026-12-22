// committed-copy — a script outside every repo that is a byte copy of a committed file at its own path (a `git archive`
// export of an old commit) is that repo's script, and a repo script is not judged for what it writes (KIT-T2172).
//
//   isCommittedCopy(path, cwd) -> boolean
//       true when a commit of the repo at `cwd` or of a registered one holds the file's content at a path the file's own
//       path ends with; false for an edited or hand-written script, and when git cannot answer.

import { execFileSync } from 'node:child_process';
import { existsSync, realpathSync } from 'node:fs';
import { basename, resolve } from 'node:path';
import { readRegistry } from './registry.mjs';

const GIT_LIMIT_MS = 10_000;

const git = (repo, args) => {
  try {
    return execFileSync('git', ['-C', repo, ...args], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'], windowsHide: true, timeout: GIT_LIMIT_MS }).trim();
  } catch { return null; }
};

const slashed = (path) => {
  const out = path.replace(/\\/g, '/');
  return process.platform === 'win32' ? out.toLowerCase() : out;
};

function holds(repo, abs) {
  const hash = git(repo, ['hash-object', `--path=${basename(abs)}`, abs]);
  if (!hash || git(repo, ['cat-file', '-e', hash]) === null) return false;
  const paths = git(repo, ['log', '--all', '--format=', '--name-only', `--find-object=${hash}`]);
  return Boolean(paths) && paths.split('\n').filter(Boolean).some((path) => slashed(abs).endsWith(`/${slashed(path)}`));
}

export function isCommittedCopy(path, cwd = process.cwd()) {
  let abs;
  try { abs = realpathSync.native(resolve(cwd, path)); } catch { return false; }
  const { projects, kitRepo } = readRegistry();
  const repos = new Set([cwd, kitRepo, ...Object.values(projects)].filter((repo) => repo && existsSync(repo)));
  return [...repos].some((repo) => holds(repo, abs));
}
