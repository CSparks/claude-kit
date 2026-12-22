// committed-copy — a script outside every repo that is a copy of a committed file at its own path (a `git archive` export
// of an old commit) is that repo's script (KIT-T2172).
//
//   isCommittedCopy(path, cwd) -> boolean
//       true when a commit of the repo at `cwd` or of a registered one holds the file's content (line endings aside) at a
//       path the file's own path ends with, and that repo still has a file there; false for an edited or hand-written
//       script, and when git cannot answer. Git runs only for a repo that has such a file, on that path's history alone.

import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, readFileSync, realpathSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { readRegistry } from './registry.mjs';

const GIT_LIMIT_MS = 10_000;

const blobId = (body) => createHash('sha1').update(`blob ${body.length}\0`).update(body).digest('hex');
const blobIds = (body) => [blobId(body), blobId(Buffer.from(body.toString('latin1').replace(/\r\n/g, '\n'), 'latin1'))];

// The trailing paths of `abs` that name a file in `repo`.
function sharedPaths(repo, abs) {
  const parts = abs.replace(/\\/g, '/').split('/');
  return parts.slice(1).map((_, i) => parts.slice(i + 1).join('/')).filter((tail) => existsSync(join(repo, tail)));
}

const git = (repo, args) => {
  try {
    return execFileSync('git', ['-C', repo, '--literal-pathspecs', ...args], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'], windowsHide: true, timeout: GIT_LIMIT_MS });
  } catch { return null; }
};

// The history walk runs only for content the repo has as an object, and stops at the newest commit holding it at a path.
const holds = (repo, paths, ids) => ids.some((id) => git(repo, ['cat-file', '-e', id]) !== null
  && Boolean(git(repo, ['log', '--all', '-n', '1', '--format=%H', `--find-object=${id}`, '--', ...paths])));

export function isCommittedCopy(path, cwd = process.cwd()) {
  let abs;
  let ids;
  try {
    abs = realpathSync.native(resolve(cwd, path));
    ids = blobIds(readFileSync(abs));
  } catch { return false; }
  const { projects, kitRepo } = readRegistry();
  const repos = new Set([cwd, kitRepo, ...Object.values(projects)].filter(Boolean));
  return [...repos].some((repo) => {
    const paths = sharedPaths(repo, abs);
    return paths.length > 0 && holds(repo, paths, ids);
  });
}
