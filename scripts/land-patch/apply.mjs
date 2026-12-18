// apply.mjs — `git apply --3way` of a backed-up patch, limited to the include patterns (KIT-T2069).
//
//   patchTargetsOf(patchText, matches) -> [path]    the paths the patch names that an include matches (renames name both ends)
//   applyPatch({ root, patch, includes }) -> { state, conflicts, report }
//     state      'clean'     every hunk applied, the index and the working tree hold the result
//                'conflicts' applied with conflict markers in `conflicts`, which are unmerged in the index
//                'failed'    git refused the patch and wrote nothing
//     conflicts  the unmerged paths
//     report     git's own error and conflict lines, each kept whole

import { spawnSync } from 'node:child_process';
import { patchTargets } from '../../hooks/lib/patch-apply.mjs';
import { unmergedPaths } from './checkout.mjs';

const GIT_APPLY_STRIP = 1;
const GIT_MAX_BUFFER = 256 * 1024 * 1024;
const REPORT_LINE = /^(?:error|warning|Applied patch|U\s|Falling back|Performing|Failed to|Cannot|fatal)/i;

export const patchTargetsOf = (patchText, matches) => patchTargets(patchText, GIT_APPLY_STRIP).filter(matches);

export function applyPatch({ root, patch, includes }) {
  const args = ['apply', '--3way', ...includes.map((pattern) => `--include=${pattern}`), patch];
  const ran = spawnSync('git', args, { cwd: root, encoding: 'utf8', windowsHide: true, maxBuffer: GIT_MAX_BUFFER });
  const report = `${ran.stdout || ''}${ran.stderr || ''}`.split(/\r?\n/).filter((line) => REPORT_LINE.test(line));
  if (ran.error) return { state: 'failed', conflicts: [], report: [`git could not run: ${ran.error.message}`] };
  if (ran.status === 0) return { state: 'clean', conflicts: [], report };
  const conflicts = unmergedPaths(root);
  return { state: conflicts.length ? 'conflicts' : 'failed', conflicts, report };
}
