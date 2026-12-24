// repo-fs.mjs — what a hook can learn of a repo from its folders alone, with no git process (KIT-T2254).
//
//   repoTop(dir)   -> the work tree holding `dir` as `git rev-parse --show-toplevel` prints it, '' when none,
//                     null when only git can tell (GIT_DIR and friends, a folder inside .git, a broken .git)
//   headCommit(top) -> the sha HEAD points at, '' when it cannot be read or the repo has no commit

import { existsSync, readFileSync, realpathSync, statSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';

const GIT_ENV = ['GIT_DIR', 'GIT_WORK_TREE', 'GIT_CEILING_DIRECTORIES', 'GIT_COMMON_DIR'];
const INSIDE_GIT_DIR = /(^|[\\/])\.git([\\/]|$)/i;
const GITDIR = /^gitdir:\s*(.+?)\s*$/m;

const read = (file) => {
  try { return readFileSync(file, 'utf8'); } catch { return ''; }
};

// The git directory of the work tree `top`: its .git folder, or the folder a .git file points at. '' when neither.
function gitDirOf(top) {
  const marker = join(top, '.git');
  try {
    if (statSync(marker).isDirectory()) return existsSync(join(marker, 'HEAD')) ? marker : '';
  } catch {
    return '';
  }
  const to = GITDIR.exec(read(marker));
  return to && existsSync(join(resolve(top, to[1]), 'HEAD')) ? resolve(top, to[1]) : '';
}

export function repoTop(dir) {
  if (GIT_ENV.some((name) => process.env[name])) return null;
  let at;
  try {
    at = realpathSync.native(dir || '.');
    if (!statSync(at).isDirectory()) return '';
  } catch {
    return '';
  }
  if (INSIDE_GIT_DIR.test(at)) return null;
  for (; ; at = dirname(at)) {
    if (existsSync(join(at, '.git'))) return gitDirOf(at) ? at.replace(/\\/g, '/') : null;
    if (dirname(at) === at) return '';
  }
}

const SHA = /^[0-9a-f]{40,}$/;

export function headCommit(top) {
  const sha = headText(top);
  return SHA.test(sha) ? sha : '';
}

function headText(top) {
  const gitDir = gitDirOf(top);
  if (!gitDir) return '';
  const head = read(join(gitDir, 'HEAD')).trim();
  if (!head.startsWith('ref: ')) return head;
  const ref = head.slice('ref: '.length);
  const shared = read(join(gitDir, 'commondir')).trim();
  const refsDir = shared ? resolve(gitDir, shared) : gitDir;
  const loose = read(join(refsDir, ref)).trim();
  if (loose) return loose;
  const packed = read(join(refsDir, 'packed-refs')).split('\n').find((line) => line.trim().endsWith(` ${ref}`));
  return packed ? packed.split(' ')[0] : '';
}
