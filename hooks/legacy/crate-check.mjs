#!/usr/bin/env node
// PostToolUse (Bash|PowerShell) + SubagentStop — the crate-check watch (KIT-T1211). A finished `cargo check|build|clippy` is
// recorded with the files it compiled, and so is a `builds --run` of one that ended with exit 0 by `builds --result`, or by the writer's stop when its run records name it as the writer (KIT-T1924); when it failed in a file another live writer holds uncommitted edits in, the call hears
// which writer and file (exit 2 shows it). A subagent that ends holding an edited crate its own last check did not cover, or
// covered and failed, is blocked once (SubagentStop exit 2) and told which crates to check. Check-id crate-check.
// A failed check also marks the crates it failed in as broken (lib/broken-crates.mjs, KIT-T1245): the failing writer hears whose
// crate it waits on, a passing check over a marked crate clears it, and a subagent stopping while it is the last writer of a
// broken crate is told; the files a `land-patch` call wrote count as that writer's edits (lib/landing-record.mjs, KIT-T2069); a run of its own still in flight over the crate counts as its check (KIT-T2067). Checks are recorded under the outermost superproject and read from every root the writer's edits and
// checks can sit under (lib/check-roots.mjs, KIT-T1722). No-ops on unadopted repos; fails open.

import { payload, gitRoot, gitRootOfFile, adopted, pathExcluded, excludeFooter } from '../lib.mjs';
import { repoRelative } from '../turn-writes.mjs';
import { liveClaimants } from '../lib/checkout-holder.mjs';
import { writerId } from '../lib/tool-writes.mjs';
import { subagentId } from '../lib/subagent-id.mjs';
import { commandCwd } from '../lib/shell-cwd.mjs';
import { shellOfTool } from '../lib/shell-segments.mjs';
import { blockedText, brokenFor, brokenIn, clearCovered, culpritText, markBroken, markTold, packageCrates } from '../lib/broken-crates.mjs';
import { checkTrees } from '../lib/check-roots.mjs';
import { cargoCompiles, crateDirOf, wasKilled, wasLinkLocked, culprits, errorFiles, nudgeText, outcomeOf, readChecks, recordCheck, unverifiedCrates } from '../lib/crate-checks.mjs';
import { runCredit, scopeOf, writerLiveRuns, writerRunCredits } from './lib/run-credits.mjs';
import { claimLandings, LAND_VERB } from '../lib/landing-record.mjs';
import { checkFault } from '../lib/check-fault.mjs';

const CHECK = 'crate-check';

const textOf = (value) => (typeof value === 'string' ? value : value && typeof value === 'object' ? Object.values(value).map(textOf).join('\n') : '');

const RESULT_READ = /(?:^|[\s;&|(])builds(?:\.cmd|\.mjs)?\s+--result\s+(run-[\w-]+)/;

// `builds --result <id>` read a detached run (KIT-T1663): the run's record says what ran and how it ended (lib/run-credits.mjs).
// A green run credits its compiles and clears the crates they had marked broken; a red, timed-out, running or unread run credits
// nothing. A run the writer never read is credited at its stop (atStop).
async function afterResult(p, root, writer) {
  const command = String((p.tool_input && p.tool_input.command) || '');
  const id = (RESULT_READ.exec(command) || [])[1];
  if (!id) return false;
  const shell = shellOfTool(p.tool_name);
  const { locateRun } = await import('../../scripts/broker/detached-run.mjs');
  const { record } = locateRun(commandCwd(command, p.cwd || process.cwd(), { shell }), id);
  const credit = runCredit(record);
  if (!credit) return true;
  recordCheck(root, { writer, ok: true, scope: credit.scope, ts: credit.ts });
  clearCovered(credit.scope, { checkedBefore: credit.ts });
  return true;
}

// A `land-patch` call (KIT-T2069) wrote files for this writer: they join its edits, so its stop asks for a check of their crates.
function afterLanding(p, writer) {
  const command = String((p.tool_input && p.tool_input.command) || '');
  if (!LAND_VERB.test(command)) return;
  const cwd = commandCwd(command, p.cwd || process.cwd(), { shell: shellOfTool(p.tool_name) });
  claimLandings(gitRoot(cwd), command, writer);
}

// Each cargo compile of the call is recorded with its own scope, from the directory its segment runs in (KIT-T1663). The output
// is one text for the whole call, so a failure in it fails every compile of the call: no crate is credited by another's pass.
function afterCheck(p, root, writer) {
  const command = String((p.tool_input && p.tool_input.command) || '');
  const compiles = cargoCompiles(command);
  if (!compiles.length) return;
  const shell = shellOfTool(p.tool_name);
  const start = p.cwd || process.cwd();
  const cwd = commandCwd(command, start, { upto: compiles[0].at, shell });
  const output = textOf(p.tool_response);
  const { failed } = outcomeOf(output, { compileOnly: compiles.every((c) => c.compileOnly) });
  const scope = [...new Set(compiles.flatMap(({ args, at }) => scopeOf(args, commandCwd(command, start, { upto: at, shell }))))];
  const killed = wasKilled(output);
  const locked = wasLinkLocked(output);
  if (!failed && !killed && !locked) {
    recordCheck(root, { writer, ok: true, scope });
    clearCovered(scope);
    return;
  }
  // A failure is pinned only on the crates its error diagnostics name (KIT-T1672): an error site, or a package cargo says failed
  // due to its errors. A check that was killed or timed out, whose linker found its output locked by another process (KIT-T1675;
  // cargo then counts the link error as the package's, so only error sites count), or whose compiler died naming no error, did
  // not finish: it credits nothing, condemns no other crate and marks none broken.
  const files = failed ? errorFiles(output, cwd) : [];
  const crates = failed && !locked ? packageCrates(output, scope) : [];
  const failedIn = [...new Set([...crates, ...files.map(crateDirOf).filter(Boolean)])];
  recordCheck(root, { writer, ok: false, scope, failed: failedIn, unfinished: killed || locked || !failedIn.length });
  if (!failedIn.length) return;
  const marked = markBroken({ output, files, crates, checker: writer, trees: checkTrees(root), treeOf: gitRootOfFile });
  marked.filter((m) => m.writer === writer).forEach((m) => markTold(m, writer));
  const waitsOn = (marked.length || files.length ? marked : brokenIn(scope)).filter((m) => m.writer && m.writer !== writer);
  const claimants = files.flatMap((f) => liveClaimants(gitRootOfFile(f)).map((c) => ({ ...c, tree: gitRootOfFile(f) })));
  const found = culprits({ files, writer, claimants, relOf: repoRelative });
  if (!found.length && !waitsOn.length) return;
  const lines = found.map(({ file, claimant }) => `  ${file.replace(/\\/g, '/')}: uncommitted edits of ${claimant.label || 'a live writer'} (agent ${claimant.agent || 'main thread'}, session ${claimant.session})`);
  const claimed = lines.length ? `Your cargo check failed in files another live writer has changed and not committed (check-id ${CHECK}, KIT-T1211):\n${lines.join('\n')}\nTell that writer (or your coordinator) now; the failure may not be yours.\n` : '';
  const broken = waitsOn.length ? `Crates this failure waits on (KIT-T1245; \`builds\` lists every broken crate):\n${blockedText(waitsOn)}\n` : '';
  process.stderr.write(`\n${broken}${claimed}${excludeFooter(CHECK)}`);
  process.exit(2);
}

function atStop(p, root, writer) {
  if (p.stop_hook_active || !subagentId(p)) return;
  const trees = checkTrees(root);
  const runs = writerRunCredits(trees, writer);
  runs.forEach((run) => clearCovered(run.scope, { checkedBefore: run.ts }));
  const unverified = unverifiedCrates({ trees, writer, checks: [...readChecks(root), ...runs, ...writerLiveRuns(trees, writer)] });
  const left = brokenFor(writer);
  if (!unverified.length && !left.length) return;
  left.forEach((m) => markTold(m, writer));
  process.stderr.write(`\n${[unverified.length && nudgeText(unverified), left.length && culpritText(left)].filter(Boolean).join('\n')}\n${excludeFooter(CHECK)}`);
  process.exit(2);
}

try {
  const p = await payload();
  const root = gitRoot();
  if (p.session_id && adopted(root) && !pathExcluded(root, CHECK, root)) {
    const writer = writerId(p.session_id, subagentId(p));
    if (p.hook_event_name === 'SubagentStop') atStop(p, root, writer);
    else if (!(await afterResult(p, root, writer))) {
      afterLanding(p, writer);
      afterCheck(p, root, writer);
    }
  }
} catch (e) {
  checkFault('crate-check', CHECK, e);
}
process.exit(0);
