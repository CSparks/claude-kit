// framework-drift/safe-git.mjs — git run against a registered framework checkout the census did not create (KIT-T2035, KIT-T2037,
// KIT-T2052). Git runs repository-defined code only through the repository's own config, so every path to git needs both: the
// checkout is registered (discover.mjs, census.mjs: a folder found only by its name is never run) AND its config passes the allowlist.
//
//   safeGit(args) -> stdout, or '' on any failure (never throws)
//   verifiedGitDir(path) -> true when `<path>/.git` is a directory, or a `gitdir:` file that points inside the checkout's parent
//     folder, and every config file git would read for it passes inertConfig (repo-config-check.mjs); state.mjs lists a checkout that
//     fails as unverified and never runs it
//
// As depth, each call turns the fsmonitor off, points the hooks path at an empty folder, ignores submodules and never prompts, all on
// the command line, which outranks the repository's config; its environment drops every GIT_* variable and sets
// GIT_CEILING_DIRECTORIES to the checkout's parent so git never falls back to a repository above it. The system config stays:
// it holds the line-ending setting of a Windows checkout, and without it every converted file reads as edited.

import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync, realpathSync, statSync } from 'node:fs';
import { dirname, isAbsolute, join, resolve, sep } from 'node:path';
import { GIT_MAX_BUFFER } from '../exec.mjs';
import { cacheDir } from '../stat-cache.mjs';
import { inertConfig } from './repo-config-check.mjs';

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

/** The git directory of a checkout: its `.git` directory, or the target of a `gitdir:` file that stands inside the checkout's parent folder; null otherwise. */
function gitDirOf(path) {
  const dotGit = join(path, '.git');
  if (statSync(dotGit).isDirectory()) return dotGit;
  const target = GITDIR_LINE.exec(readFileSync(dotGit, 'utf8'))?.[1];
  if (!target) return null;
  const gitDir = real(isAbsolute(target) ? target : resolve(path, target));
  return gitDir.startsWith(real(dirname(path)) + sep) ? gitDir : null;
}

/** The config files git reads from a git directory: its own (or its common directory's, for a linked worktree) and a worktree config. */
function configFiles(gitDir) {
  const common = existsSync(join(gitDir, 'commondir')) ? resolve(gitDir, readFileSync(join(gitDir, 'commondir'), 'utf8').trim()) : gitDir;
  return [join(common, 'config'), join(common, 'config.worktree'), join(gitDir, 'config.worktree')];
}

export function verifiedGitDir(path) {
  try {
    const gitDir = gitDirOf(path);
    if (!gitDir) return false;
    return configFiles(gitDir).every((file) => !existsSync(file) || inertConfig(readFileSync(file, 'utf8')));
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
