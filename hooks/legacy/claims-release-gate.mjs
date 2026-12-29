#!/usr/bin/env node
// PreToolUse (Bash|PowerShell) — `claims --release` is the main thread's verb (KIT-T1287, KIT-T1288).
// SUBAGENT: a command whose de-quoted shell tokens name the claims script or shim with a release, or the release functions, is
// refused in any spelling (lib/claims-release-match.mjs). MAIN THREAD: a plain `claims --release <id>` is stamped, a one-use
// nonce exported to that command; scripts/claims.mjs refuses to run without it, so a spelling this hook misses still fails
// there (lib/claims-stamp.mjs). The roster and the claims decide whether the named agent has been quiet long enough.
// SUBAGENT, check-id hook-entry-run (KIT-T1357): a command that runs a kit hook entry point (lib/hook-entries.mjs) is
// refused: a hook takes its stdin as the harness's payload, so a made-up TaskStop piped into agent-roster.mjs would
// release another agent's claims. Only the harness runs hooks; tests spawn them from test files. A non-test script whose
// code spawns an entry (a scratch probe) is refused under the same check (KIT-T2018).
// Check-id claims-release. The block no-ops on unadopted repos; fails open.

import { payload, gitRoot, adopted, pathExcluded, excludeFooter } from '../lib.mjs';
import { subagentId } from '../lib/subagent-id.mjs';
import { namesDone, namesRelease, releaseTarget } from './lib/claims-release-match.mjs';
import { issueStamp, plainDone, recordDoneCall, stampedCommand } from '../lib/claims-stamp.mjs';
import { hookEntryNames, runsHookEntry, spawnsHookEntry, unreadablePart } from './lib/hook-entries.mjs';
import { checkFault } from '../lib/check-fault.mjs';

// The entry file the command names, for its test file's name in the block; null when it is spelled past a plain match.
const hookEntryName = (command) => [...hookEntryNames()].find((n) => new RegExp(`(?:^|[\\\\/\\s"'])${n.replace('.', '\\.')}(?![\\w.-])`).test(command)) || null;

const CHECK = 'claims-release';
const HOOK_RUN_CHECK = 'hook-entry-run';

const rewrite = (p, input, command, id) => process.stdout.write(JSON.stringify({ hookSpecificOutput: { hookEventName: 'PreToolUse', updatedInput: { ...input, command: stampedCommand(command, p.tool_name, issueStamp(id)) } } }));

try {
  const p = await payload();
  const input = p.tool_input || {};
  const command = String(input.command || '');
  if (subagentId(p)) {
    const root = gitRoot();
    if (namesRelease(command, p.tool_name) && adopted(root) && !pathExcluded(root, CHECK, root)) {
      process.stderr.write(`\nBLOCKED: \`claims --release\` is the main thread's verb (KIT-T1287): a subagent cannot declare another agent dead.\nRaise it to the main thread, naming the agent id and why its claims should go.\n${excludeFooter(CHECK)}`);
      process.exit(2);
    }
    if (runsHookEntry(command, p.tool_name) && adopted(root) && !pathExcluded(root, HOOK_RUN_CHECK, root)) {
      const part = unreadablePart(command, p.tool_name);
      if (part) {
        process.stderr.write(`\nBLOCKED: this command could not be read at ${part}, so it is refused unjudged (KIT-T1357): a line that may hide a hook run must read whole.\nInstead, write that part plainly. For an exit status end with \`echo "exit=$?"\`; a plain \`\${name}\` is read, an indexed or operator form is not.\n${excludeFooter(HOOK_RUN_CHECK)}`);
        process.exit(2);
      }
      const test = `hooks/${(hookEntryName(command) || '<name>.mjs').replace(/\.mjs$/, '')}.test.mjs`;
      process.stderr.write(`\nBLOCKED: this command runs a kit hook entry point (KIT-T1357); only the harness runs hooks.\nInstead, run its test file by name: \`node ${test} > <scratchpad>/<name>.txt 2>&1\`, then Read that file; the test spawns the hook against throwaway state (CLAUDE_KIT_HOLDERS_DIR, CLAUDE_KIT_TURN_STATE). To see a block's text, add an assertion to that test or import the hooks/lib function that builds it (KIT-T1650); to read a gate's verdict on a live call, raise it to the main thread.\nWhy: a hook takes its stdin as the harness's payload, so a subagent that feeds one acts with the harness's authority (a made-up TaskStop releases another agent's claims).\n${excludeFooter(HOOK_RUN_CHECK)}`);
      process.exit(2);
    }
    const probe = adopted(root) && !pathExcluded(root, HOOK_RUN_CHECK, root) ? spawnsHookEntry(command, p.tool_name, { cwd: p.cwd || process.cwd() }) : null;
    if (probe) {
      process.stderr.write(`\nBLOCKED: this command runs ${probe}, a script whose code spawns a kit hook entry point (KIT-T1357, KIT-T2018); only the harness and test files run hooks.\nInstead, put the run in the hook's test file (\`node hooks/<name>.test.mjs > <scratchpad>/<name>.txt 2>&1\`, then Read it), or import the hooks/lib function that builds what you want to measure.\nWhy: a hook takes its stdin as the harness's payload, so a script that feeds one acts with the harness's authority.\n${excludeFooter(HOOK_RUN_CHECK)}`);
      process.exit(2);
    }
  }
  // A plain `--done` passes untouched with its caller on record; any other `--done` would spend another call's record.
  if (namesDone(command, p.tool_name)) {
    const files = plainDone(command, p.tool_name);
    const root = gitRoot();
    if (files) recordDoneCall({ files, cwd: p.cwd || process.cwd(), caller: { session: p.session_id || '', agent: subagentId(p) || '' }, call: p.tool_use_id || '' });
    else if (adopted(root) && !pathExcluded(root, CHECK, root)) {
      process.stderr.write(`\nBLOCKED: \`claims --done\` runs only as a command of its own (KIT-T2567).\nSend it alone, the files written out and nothing else on the line: claims --done <file> [<file> ...]\n${excludeFooter(CHECK)}`);
      process.exit(2);
    }
  } else {
    // `--release` is stamped for the main thread alone.
    const id = subagentId(p) ? '' : releaseTarget(command, p.tool_name);
    if (id) rewrite(p, input, command, id);
  }
} catch (e) {
  checkFault('claims-release-gate', CHECK, e);
}
process.exit(0);
