// framework-drift/safe-git.mjs — git run against a registered framework checkout the census did not create (KIT-T2035, KIT-T2037).
// Git runs repository-defined code only through the repository's own config, so the census runs git only in a registered
// checkout (discover.mjs, census.mjs): a folder found only by its name is never run. This file hardens the calls that do run.
//
//   safeGit(args) -> stdout, or '' on any failure (never throws)
//   verifiedGitDir(path) -> true when `<path>/.git` is a directory, or a `gitdir:` file that points inside the checkout's parent folder
//
// Each call turns the fsmonitor off, points the hooks path at an empty folder, ignores submodules and never prompts, all on the
// command line, which outranks the repository's config; its environment drops every GIT_* variable and sets
// GIT_CEILING_DIRECTORIES to the checkout's parent so git never falls back to a repository above it. The system config stays:
// it holds the line-ending setting of a Windows checkout, and without it every converted file reads as edited.

import { execFileSync } from 'node:child_process';
import { mkdirSync, readFileSync, realpathSync, statSync } from 'node:fs';
import { dirname, isAbsolute, join, resolve, sep } from 'node:path';
import { GIT_MAX_BUFFER } from '../exec.mjs';
import { cacheDir } from '../stat-cache.mjs';

const CALL_LIMIT_MS = 30_000;
const GITDIR_LINE = /^gitdir:\s*(.+?)\s*$/m;
const EMPTY_HOOKS = 'empty-hooks';
const CHECKOUT_FLAG = '-C';

function emptyHooksDir() {
  const dir = join(cacheDir(), EMPTY_HOOKS);
  try { mkdirSync(dir, { recursive: true }); } catch { /* git then finds no hooks at a missing path as well */ }
  return dir;
}

const real = (path) => { try { return realpathSync.native(path); } catch { return resolve(path); } };

export function verifiedGitDir(path) {
  try {
    const dotGit = join(path, '.git');
    if (statSync(dotGit).isDirectory()) return true;
    const target = GITDIR_LINE.exec(readFileSync(dotGit, 'utf8'))?.[1];
    if (!target) return false;
    return real(isAbsolute(target) ? target : resolve(path, target)).startsWith(real(dirname(path)) + sep);
  } catch {
    return false;
  }
}

const withoutGitVariables = (env) => Object.fromEntries(Object.entries(env).filter(([key]) => !key.startsWith('GIT_')));

export function safeGit(args) {
  const at = args.indexOf(CHECKOUT_FLAG);
  const checkout = at === -1 ? null : args[at + 1];
  const hardened = ['-c', 'core.fsmonitor=false', '-c', `core.hooksPath=${emptyHooksDir()}`, '-c', 'core.pager=cat', '-c', 'diff.ignoreSubmodules=all', '-c', 'status.submoduleSummary=false', ...args];
  const env = { ...withoutGitVariables(process.env), GIT_TERMINAL_PROMPT: '0', GIT_OPTIONAL_LOCKS: '0', ...(checkout ? { GIT_CEILING_DIRECTORIES: dirname(resolve(checkout)) } : {}) };
  try {
    return execFileSync('git', hardened, { encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'], windowsHide: true, maxBuffer: GIT_MAX_BUFFER, timeout: CALL_LIMIT_MS, env });
  } catch {
    return '';
  }
}
