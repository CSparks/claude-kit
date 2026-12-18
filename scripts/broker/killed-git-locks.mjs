// killed-git-locks.mjs — the `.git/index.lock` a killed git leaves behind (KIT-T2126). The broker's timeout and cancel kills end a whole
// process tree with a hard kill (taskkill /T /F, SIGKILL); a git inside it that is writing the index never removes its lock, and every
// later `git add` or `git commit` in that repository fails until someone deletes the file.
//
//   releaseKilledGitLocks({ cwd, sinceMs, list })   -> [path] of the index locks removed
//     Removes `<git dir>/index.lock` of the repository holding `cwd` only when the lock was written since `sinceMs` (the run's start)
//     and the process list shows no git process at all: a live git, or a list that could not be read, leaves the file alone.
//     `list` returns the process rows ({ name }); the default reads the machine's.

import { existsSync, rmSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { gitTry } from '../../hooks/lib/exec.mjs';
import { listProcesses } from './build-contention.mjs';

const GIT_PROCESS = /^git(?:-[\w-]+)?(?:\.exe)?$/i;

export function releaseKilledGitLocks({ cwd, sinceMs, list = listProcesses }) {
  const found = gitTry(['rev-parse', '--absolute-git-dir'], cwd);
  if (!found.ok) return [];
  const lock = join(found.out.trim(), 'index.lock');
  if (!existsSync(lock) || statSync(lock).mtimeMs < sinceMs) return [];
  const rows = list();
  if (!rows.length || rows.some((row) => GIT_PROCESS.test(row.name))) return [];
  try { rmSync(lock); } catch { return []; }
  return [lock];
}

/** The line a kill appends to the run's output for each lock it removed, '' for none. */
export const releasedLine = (removed) => (removed.length ? `[broker] removed ${removed.join(', ')}, left by a git the kill ended\n` : '');
