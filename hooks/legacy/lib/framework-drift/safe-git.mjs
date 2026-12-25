// framework-drift/safe-git.mjs — git run against a registered framework checkout the census did not create (KIT-T2035, KIT-T2037,
// KIT-T2052). Git runs repository-defined code only through the repository's own config, so every path to git needs both: the
// checkout is registered (discover.mjs, census.mjs: a folder found only by its name is never run) AND its config passes the allowlist.
//
//   safeGit(args) -> stdout, or '' on any failure or when the checkout is not verified (never throws); the checkout is the
//     argument after `-C`
//   verifiedGitDir(path) -> true when gitPaths (git-dir-check.mjs) finds the checkout's exact git directory, common directory and
//     work tree, and every config file git would read there passes inertConfig (repo-config-check.mjs); state.mjs lists a checkout
//     that fails as unverified and never runs it
//
// The paths that were checked are the paths git is given: GIT_DIR, GIT_COMMON_DIR and GIT_WORK_TREE name them exactly, and
// safe.bareRepository=explicit keeps git from discovering a bare repository, so git cannot use a repository other than the one
// judged (a parse difference, a folder with no git directory, a parent repository). As depth, each call turns the fsmonitor off,
// points the hooks path at an empty folder, ignores submodules and never prompts, all on the command line, which outranks the
// repository's config; its environment drops every other GIT_* variable. The system config stays: it holds the line-ending setting
// of a Windows checkout, and without it every converted file reads as edited.

import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { GIT_MAX_BUFFER } from '../../../lib/exec.mjs';
import { cacheDir } from '../../../lib/stat-cache.mjs';
import { gitPaths } from './git-dir-check.mjs';
import { inertConfig } from './repo-config-check.mjs';

const CALL_LIMIT_MS = 30_000;
const EMPTY_HOOKS = 'empty-hooks';
const CHECKOUT_FLAG = '-C';

function emptyHooksDir() {
  const dir = join(cacheDir(), EMPTY_HOOKS);
  try { mkdirSync(dir, { recursive: true }); } catch { /* git then finds no hooks at a missing path as well */ }
  return dir;
}

/** The config files git reads for these paths: the common directory's config and worktree config, and the git directory's worktree config. */
const configFiles = ({ gitDir, commonDir }) => [join(commonDir, 'config'), join(commonDir, 'config.worktree'), join(gitDir, 'config.worktree')];

/** The checked paths of a checkout whose config passes the allowlist, or null. */
function verifiedPaths(path) {
  try {
    const paths = gitPaths(path);
    if (!paths) return null;
    return configFiles(paths).every((file) => !existsSync(file) || inertConfig(readFileSync(file, 'utf8'))) ? paths : null;
  } catch {
    return null;
  }
}

export const verifiedGitDir = (path) => verifiedPaths(path) !== null;

const withoutGitVariables = (env) => Object.fromEntries(Object.entries(env).filter(([key]) => !key.startsWith('GIT_')));

export function safeGit(args) {
  const at = args.indexOf(CHECKOUT_FLAG);
  const paths = at === -1 ? null : verifiedPaths(args[at + 1]);
  if (!paths) return '';
  const hardened = ['-c', 'safe.bareRepository=explicit', '-c', 'core.fsmonitor=false', '-c', `core.hooksPath=${emptyHooksDir()}`, '-c', 'core.pager=cat', '-c', 'diff.ignoreSubmodules=all', '-c', 'status.submoduleSummary=false', ...args];
  const env = { ...withoutGitVariables(process.env), GIT_TERMINAL_PROMPT: '0', GIT_OPTIONAL_LOCKS: '0', GIT_DIR: paths.gitDir, GIT_COMMON_DIR: paths.commonDir, GIT_WORK_TREE: paths.workTree };
  try {
    return execFileSync('git', hardened, { encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'], windowsHide: true, maxBuffer: GIT_MAX_BUFFER, timeout: CALL_LIMIT_MS, env });
  } catch {
    return '';
  }
}
