// shell-checks-list — the checks of one shell call that share a process, and the one reader of the hook wiring (KIT-T2257).
// hooks.json names the group once per event (`compat-run.mjs shell-checks.mjs`); this list says which checks that line runs, in the
// order their texts are printed.
//
//   SHELL_GROUP                     the script name of the group line
//   SHELL_CHECKS                    event -> the check scripts, in order
//   checksFor(event, tool)          -> the checks that judge this call; for a tool that is no shell, those that judge every tool
//   wiredHooks(hooksJsonPath)       -> [{ event, matcher, script, args, timeout }], the group line expanded into its checks; matcher
//                                      is undefined for a check that judges every tool. Throws when the file cannot be read
//   runsApart(env?)                 -> true when the switch back is set: each check runs in its own processes, as before the group

import { existsSync, readFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { join } from 'node:path';

export const SHELL_GROUP = 'shell-checks.mjs';
export const APART_ENV = 'CLAUDE_KIT_SHELL_CHECKS';
export const APART_FILE = 'claude-kit-shell-checks-apart';
const APART = 'apart';
const SHELL_TOOLS = ['Bash', 'PowerShell'];
const LAUNCHED = /compat-run\.mjs"?\s+([a-z0-9-]+\.mjs)((?:\s+\S+)*)/;

export const SHELL_CHECKS = {
  PreToolUse: [
    'legacy-freeze-gate.mjs',
    'commit-gate.mjs',
    'registry-guard.mjs',
    'branch-guard.mjs',
    'worktree-guard.mjs',
    'query-gate.mjs',
    'store-shell-gate.mjs',
    'source-shell-gate.mjs',
    'tree-delete-gate.mjs',
    'python-stdin-gate.mjs',
    'test-exe-in-place-gate.mjs',
    'license-guard.mjs',
    'upstream-gate.mjs',
    'progress.mjs',
    'shell-writes.mjs',
    'hand-write-detect.mjs',
    'wait-poll.mjs',
    'broker-log-gate.mjs',
    'broker-wait-gate.mjs',
    'broker-agent-tag.mjs',
    'build-wrap.mjs',
    'claims-release-gate.mjs',
    'row-tag.mjs',
  ],
  PostToolUse: [
    'git-pull-hydrate.mjs',
    'commit-stamp.mjs',
    'shell-writes.mjs',
    'hand-write-detect.mjs',
    'crate-check.mjs',
    'receipt-note.mjs',
    'progress.mjs',
    'orphan-reaper.mjs',
    'broken-crate-notice.mjs',
    'search-telemetry.mjs',
  ],
  PostToolUseFailure: ['broker-wait-release.mjs', 'hand-write-detect.mjs'],
};
const EVERY_TOOL = new Set(['PostToolUse broken-crate-notice.mjs']);
const judgesEveryTool = (event, script) => EVERY_TOOL.has(`${event} ${script}`);

export const checksFor = (event, tool) => (SHELL_CHECKS[event] || []).filter((script) => SHELL_TOOLS.includes(tool) || judgesEveryTool(event, script));

export function wiredHooks(hooksJsonPath) {
  const wiring = JSON.parse(readFileSync(hooksJsonPath, 'utf8')).hooks || {};
  return Object.entries(wiring).flatMap(([event, groups]) => (groups || []).flatMap(({ matcher, hooks }) => (hooks || []).flatMap(({ command, timeout }) => {
    const [, script, rest = ''] = LAUNCHED.exec(command || '') || [];
    if (!script) return [];
    if (script !== SHELL_GROUP) return [{ event, matcher, script, args: rest.trim().split(/\s+/).filter(Boolean), timeout }];
    return (SHELL_CHECKS[event] || []).map((check) => ({ event, matcher: judgesEveryTool(event, check) ? undefined : SHELL_TOOLS.join('|'), script: check, args: [], timeout }));
  })));
}

export function runsApart(env = process.env) {
  if (env[APART_ENV]) return env[APART_ENV] === APART;
  return existsSync(join(env.CLAUDE_HOME || join(homedir(), '.claude'), APART_FILE));
}
