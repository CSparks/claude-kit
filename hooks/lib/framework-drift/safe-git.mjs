// framework-drift/safe-git.mjs — git run against a checkout the census did not create (KIT-T2035). A repository's own config can
// name a program git runs on `status` (core.fsmonitor) or on any hook event; the census reads repositories it only found by name.
//
//   safeGit(args) -> stdout, or '' on any failure (never throws)
//   verifiedGitDir(path) -> true when `<path>/.git` is a directory, or a `gitdir:` file that points inside the checkout's parent folder
//
// Each call turns the fsmonitor off, points the hooks path at an empty folder (both on the command line, which outranks the
// repository's config) and never prompts. The system config stays: it holds the line-ending setting of a Windows checkout, and
// without it every converted file reads as edited. The repository's own config is still read: a filter or textconv driver named
// there is not switched off by a flag, so a checkout whose `.git` is not verified is never run at all (state.mjs lists it unread).

import { execFileSync } from 'node:child_process';
import { mkdirSync, readFileSync, realpathSync, statSync } from 'node:fs';
import { dirname, isAbsolute, join, resolve, sep } from 'node:path';
import { GIT_MAX_BUFFER } from '../exec.mjs';
import { cacheDir } from '../stat-cache.mjs';

const CALL_LIMIT_MS = 30_000;
const GITDIR_LINE = /^gitdir:\s*(.+?)\s*$/m;
const EMPTY_HOOKS = 'empty-hooks';

function emptyHooksDir() {
  const dir = join(cacheDir(), EMPTY_HOOKS);
  try { mkdirSync(dir, { recursive: true }); } catch { /* git then finds no hooks at a missing path as well */ }
  return dir;
}

const real = (path) => { try { return realpathSync.native(path); } catch { return resolve(path); } };

export function verifiedGitDir(path) {
  const dotGit = join(path, '.git');
  try {
    const stat = statSync(dotGit);
    if (stat.isDirectory()) return true;
    const target = GITDIR_LINE.exec(readFileSync(dotGit, 'utf8'))?.[1];
    if (!target) return false;
    const gitDir = real(isAbsolute(target) ? target : resolve(path, target));
    const parent = real(dirname(path));
    return gitDir.startsWith(parent + sep);
  } catch {
    return false;
  }
}

export function safeGit(args) {
  const hardened = ['-c', 'core.fsmonitor=false', '-c', `core.hooksPath=${emptyHooksDir()}`, '-c', 'core.pager=cat', ...args];
  const env = { ...process.env, GIT_TERMINAL_PROMPT: '0', GIT_OPTIONAL_LOCKS: '0' };
  try {
    return execFileSync('git', hardened, { encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'], windowsHide: true, maxBuffer: GIT_MAX_BUFFER, timeout: CALL_LIMIT_MS, env });
  } catch {
    return '';
  }
}
