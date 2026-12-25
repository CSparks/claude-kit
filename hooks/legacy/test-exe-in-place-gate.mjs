#!/usr/bin/env node
// PreToolUse (Bash|PowerShell) — a CMake test program is run from a copy, never in place (check-id test-exe-in-place, KIT-T1802).
// Windows keeps a running exe's file locked, so one long run of build/tests/Debug/<Name>.exe blocks the link of that target for
// every other writer (LNK1168). The block gives the exact command that copies the exe beside itself, runs the copy and deletes it
// (scripts/broker/test-exe-copy.mjs, the runner a held `cargo test` already uses: KIT-T1677). A run of a copy, a --list-tests, help or
// version call, a build and any program CTest does not name pass (cmake-test-exe.mjs, in-place-test-runs.mjs).
// exit 2 = block, 0 = allow. Applies to every caller in an adopted repo; fails open on any error.

import { relative } from 'node:path';
import { payload, adopted, excludeFooter, pathExcluded } from '../lib.mjs';
import { gitRootOfFileChecked } from '../lib/paths.mjs';
import { inPlaceTestRuns } from './lib/in-place-test-runs.mjs';
import { shellOfTool } from '../lib/shell-segments.mjs';
import { BROKER_DIR } from './lib/broker-dir.mjs';
import { checkFault } from '../lib/check-fault.mjs';
import { HARNESS_FOREGROUND_S, MAX_FOREGROUND_WAIT_S } from '../../scripts/broker/wait-limits.mjs';

const CHECK = 'test-exe-in-place';
const COPY_RUNNER = `${BROKER_DIR}/test-exe-copy.mjs`;

const message = ({ word, exe, args }) => {
  const copyRun = ['node', `"${COPY_RUNNER}"`, `"${exe.replace(/\\/g, '/')}"`, ...args].join(' ');
  return `
BLOCKED: ${word} is a CMake test program run in place (${CHECK}).
  Windows keeps a running exe's file locked, so a long run stops every other writer's link of that target (LNK1168, LNK1104).
Run a copy: it is made beside the exe (the same DLLs and exe-relative paths), runs with your arguments in your directory, is deleted
when it ends and returns the test's exit code. Start it from the directory you would have run the exe from:
  ${copyRun}
A run past about ${MAX_FOREGROUND_WAIT_S} s is ONE call: builds --run "${copyRun.replace(/"/g, '\\"')}" --out target/<file> --timeout ${MAX_FOREGROUND_WAIT_S} --tool-timeout ${HARNESS_FOREGROUND_S}
A --list-tests, --help or --version call, a build, and a run of a copy pass.
${excludeFooter(CHECK)}`;
};

try {
  const p = await payload();
  const command = String((p.tool_input && p.tool_input.command) || '');
  const runs = command ? inPlaceTestRuns(command, { cwd: process.cwd(), shell: shellOfTool(p.tool_name) }) : [];
  for (const run of runs) {
    const root = gitRootOfFileChecked(run.exe);
    if (!adopted(root) || pathExcluded(root, CHECK, relative(root, run.exe).replace(/\\/g, '/'))) continue;
    process.stderr.write(message(run));
    process.exit(2);
  }
} catch (e) {
  checkFault('test-exe-in-place-gate', CHECK, e);
}
process.exit(0);
