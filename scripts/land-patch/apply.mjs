// apply.mjs — `git apply` of a backed-up patch, limited to the include patterns (KIT-T2069, KIT-T2074). Git is the only parser of
// the patch: the paths it will write come from `git apply --numstat -z` on the very bytes `git apply --3way` is then given on
// stdin, with the same --include list, so no check reads a different patch than the one applied.
//
//   scrubGitEnv(env)                       delete every GIT_* variable, so no environment redirects the git calls of the verb
//   patchTargets({ root, bytes, includes }) -> [path]   the paths git would write (renames name both ends); throws when git
//                                                       cannot read the patch
//   applyPatch({ root, bytes, includes }) -> { state, conflicts, report }
//     state      'clean'     every hunk applied, the index and the working tree hold the result
//                'conflicts' applied with conflict markers in `conflicts`, which are unmerged in the index
//                'failed'    git refused the patch and wrote nothing
//     conflicts  the unmerged paths
//     report     git's own error and conflict lines, each kept whole

import { spawnSync } from 'node:child_process';
import { unmergedPaths } from './checkout.mjs';

const GIT_MAX_BUFFER = 256 * 1024 * 1024;
const REPORT_LINE = /^(?:error|warning|Applied patch|U\s|Falling back|Performing|Failed to|Cannot|fatal)/i;
const NUMSTAT_LINE = /^\S+\t\S+\t([\s\S]*)$/;

export function scrubGitEnv(env = process.env) {
  Object.keys(env).filter((name) => /^GIT_/i.test(name)).forEach((name) => { delete env[name]; });
}

const includeArgs = (includes) => includes.map((pattern) => `--include=${pattern}`);

function runGit(root, args, bytes) {
  return spawnSync('git', args, { cwd: root, input: bytes, windowsHide: true, maxBuffer: GIT_MAX_BUFFER });
}

export function patchTargets({ root, bytes, includes }) {
  const ran = runGit(root, ['apply', '--numstat', '-z', ...includeArgs(includes), '-'], bytes);
  if (ran.error || ran.status !== 0) throw new Error(`git cannot read the patch: ${(ran.error && ran.error.message) || String(ran.stderr || '').trim()}`);
  const fields = String(ran.stdout || '').split('\0');
  const paths = [];
  for (let i = 0; i < fields.length; i++) {
    if (!fields[i]) continue;
    const line = NUMSTAT_LINE.exec(fields[i]);
    if (!line) throw new Error(`git apply --numstat printed a line this verb cannot read: ${JSON.stringify(fields[i])}`);
    if (line[1]) paths.push(line[1]);
    else { paths.push(fields[i + 1], fields[i + 2]); i += 2; }
  }
  return [...new Set(paths.filter(Boolean))];
}

export function applyPatch({ root, bytes, includes }) {
  const ran = runGit(root, ['apply', '--3way', ...includeArgs(includes), '-'], bytes);
  const report = `${ran.stdout || ''}${ran.stderr || ''}`.split(/\r?\n/).filter((line) => REPORT_LINE.test(line));
  if (ran.error) return { state: 'failed', conflicts: [], report: [`git could not run: ${ran.error.message}`] };
  if (ran.status === 0) return { state: 'clean', conflicts: [], report };
  const conflicts = unmergedPaths(root);
  return { state: conflicts.length ? 'conflicts' : 'failed', conflicts, report };
}
