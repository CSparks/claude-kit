// framework-drift/git-dir-check.mjs — the exact git directory, common directory and work tree git will use for a checkout
// (KIT-T2037, KIT-T2052), read the way git reads them and refused on any doubt, so the directory the config check judges is the
// one the census runs git in (safe-git.mjs passes these paths to git as GIT_DIR, GIT_COMMON_DIR and GIT_WORK_TREE).
//
//   gitPaths(path) -> { gitDir, commonDir, workTree } with absolute real paths, or null (unverified)
//   readGitPointer(text, prefix) -> the target of a pointer file, or null
//
// `.git` is a real directory, or a file whose whole text is `gitdir: <path>` and one line end: the literal prefix at offset 0,
// only a trailing CR or LF stripped (git strips no other whitespace), no leading or trailing whitespace in the path and no second
// line. A linked worktree's `commondir` file is read by the same rule. The git directory must hold HEAD, objects and refs (a
// folder with none falls to git's own discovery of a bare repository or a parent repository, so it is refused instead), and the
// `.git` entry is never a symbolic link. The gitdir pointer must stand inside the checkout's parent folder.

import { existsSync, lstatSync, readFileSync, realpathSync, statSync } from 'node:fs';
import { dirname, isAbsolute, join, resolve, sep } from 'node:path';

const GITDIR_PREFIX = 'gitdir: ';
const LINE_END = /[\r\n]+$/;
const ANY_LINE_BREAK = /[\r\n]/;
const EDGE_SPACE = /^\s|\s$/;

const real = (path) => { try { return realpathSync.native(path); } catch { return resolve(path); } };

/** The target of a pointer file's text, or null: `prefix` at offset 0, the rest one line with no leading or trailing whitespace. */
export function readGitPointer(text, prefix = '') {
  if (!text.startsWith(prefix)) return null;
  const target = text.slice(prefix.length).replace(LINE_END, '');
  if (!target || ANY_LINE_BREAK.test(target) || EDGE_SPACE.test(target)) return null;
  return target;
}

function gitDirOf(path) {
  const dotGit = join(path, '.git');
  if (lstatSync(dotGit).isSymbolicLink()) return null;
  if (statSync(dotGit).isDirectory()) return real(dotGit);
  const target = readGitPointer(readFileSync(dotGit, 'utf8'), GITDIR_PREFIX);
  if (!target) return null;
  const gitDir = real(isAbsolute(target) ? target : resolve(path, target));
  return gitDir.startsWith(real(dirname(path)) + sep) ? gitDir : null;
}

function commonDirOf(gitDir) {
  const file = join(gitDir, 'commondir');
  if (!existsSync(file)) return gitDir;
  const target = readGitPointer(readFileSync(file, 'utf8'));
  return target ? real(resolve(gitDir, target)) : null;
}

const isFile = (path) => { try { return statSync(path).isFile(); } catch { return false; } };
const isDir = (path) => { try { return statSync(path).isDirectory(); } catch { return false; } };

export function gitPaths(path) {
  try {
    const gitDir = gitDirOf(path);
    const commonDir = gitDir && commonDirOf(gitDir);
    if (!gitDir || !commonDir) return null;
    if (!isFile(join(gitDir, 'HEAD')) || !isDir(join(commonDir, 'objects')) || !isDir(join(commonDir, 'refs'))) return null;
    return { gitDir, commonDir, workTree: real(path) };
  } catch {
    return null;
  }
}
