#!/usr/bin/env node
// PostToolUse (Bash|PowerShell) + SubagentStop — the crate-check watch (KIT-T1211). A finished `cargo check|build|clippy` is
// recorded with the files it compiled, and so is a `builds --run` of one that `builds --result` read as ended with exit 0; when it failed in a file another live writer holds uncommitted edits in, the call hears
// which writer and file (exit 2 shows it). A subagent that ends holding an edited crate its own last check did not cover, or
// covered and failed, is blocked once (SubagentStop exit 2) and told which crates to check. Check-id crate-check.
// A failed check also marks the crates it failed in as broken (lib/broken-crates.mjs, KIT-T1245): the failing writer hears whose
// crate it waits on, a passing check over a marked crate clears it, and a subagent stopping while it is the last writer of a
// broken crate is told. No-ops on unadopted repos; fails open.

import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { payload, gitRoot, gitRootOfFile, adopted, pathExcluded, excludeFooter } from './lib.mjs';
import { repoRelative } from './turn-writes.mjs';
import { liveClaimants } from './lib/checkout-holder.mjs';
import { writerId } from './lib/tool-writes.mjs';
import { subagentId } from './lib/subagent-id.mjs';
import { commandCwd } from './lib/shell-cwd.mjs';
import { shellOfTool } from './lib/shell-segments.mjs';
import { compiledScope } from '../scripts/broker/cargo-scope-dirs.mjs';
import { findReal } from '../scripts/broker/build-run.mjs';
import { blockedText, brokenFor, brokenIn, clearCovered, culpritText, markBroken, markTold, packageCrates } from './lib/broken-crates.mjs';
import { cargoCompiles, crateDirOf, exitCoversEveryCompile, wasKilled, wasLinkLocked, culprits, errorFiles, nudgeText, outcomeOf, readChecks, recordCheck, unverifiedCrates } from './lib/crate-checks.mjs';

const CHECK = 'crate-check';

const textOf = (value) => (typeof value === 'string' ? value : value && typeof value === 'object' ? Object.values(value).map(textOf).join('\n') : '');

function scopeOf(args, cwd) {
  try {
    return compiledScope(args, cwd, findReal('cargo') || 'cargo').scope.filter((s) => !s.startsWith('!'));
  } catch {
    return [cwd];
  }
}

function submodulePaths(root) {
  try {
    const file = join(root, '.gitmodules');
    return existsSync(file) ? [...readFileSync(file, 'utf8').matchAll(/^\s*path\s*=\s*(\S+)/gm)].map((m) => join(root, m[1])) : [];
  } catch {
    return [];
  }
}

const RESULT_READ = /(?:^|[\s;&|(])builds(?:\.cmd|\.mjs)?\s+--result\s+(run-[\w-]+)/;
const ENDED = 'ended';

// `builds --result <id>` read a detached run (KIT-T1663): the run's record, not its output file, says what ran and how it
// ended. An ended run whose exit of 0 speaks for every cargo compile in its command credits those compiles, dated when the run
// started, so an edit made after it began stays unverified. A red, timed-out, running or unread run credits nothing.
async function afterResult(p, root, writer) {
  const command = String((p.tool_input && p.tool_input.command) || '');
  const id = (RESULT_READ.exec(command) || [])[1];
  if (!id) return false;
  const shell = shellOfTool(p.tool_name);
  const { locateRun } = await import('../scripts/broker/detached-run.mjs');
  const { record } = locateRun(commandCwd(command, p.cwd || process.cwd(), { shell }), id);
  if (!record || record.status !== ENDED || record.exit !== 0 || !exitCoversEveryCompile(record.command)) return true;
  const compiles = cargoCompiles(record.command);
  if (!compiles.length) return true;
  const scope = [...new Set(compiles.flatMap(({ args, at }) => scopeOf(args, commandCwd(record.command, record.cwd, { upto: at }))))];
  recordCheck(root, { writer, ok: true, scope, ts: Date.parse(record.startedAt) });
  return true;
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
  const marked = markBroken({ output, files, crates, checker: writer, trees: [root, ...submodulePaths(root)], treeOf: gitRootOfFile });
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
  const unverified = unverifiedCrates({ trees: [root, ...submodulePaths(root)], writer, checks: readChecks(root) });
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
    else if (!(await afterResult(p, root, writer))) afterCheck(p, root, writer);
  }
} catch {
  /* a watch never wedges a tool call */
}
process.exit(0);
