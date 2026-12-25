#!/usr/bin/env node
// PreToolUse (Bash|PowerShell) — every Rust build runs under the machine build budget (KIT-D135). A foreground command that
// runs cargo, cargo-nextest or cargo-ndk, itself or from a script it names (KIT-T2236), needs bin/build-shims first on PATH,
// and a `builds --run` / `builds --wait` needs the
// writer id exported, so the build's hold and the run record name the writer. A call lacking them is BLOCKED once with the exact
// command to resend; a resend that carries the prefix passes untouched. The hook never rewrites a call's input: auto mode's
// classifier gives no verdict on a call a hook changed after review (KIT-T1924, as for Agent calls in KIT-T897).
// Background commands are tagged by row-tag. Fail-open: a throw exits 0.

import { payload } from '../lib.mjs';
import { shimmedCommand, splitGitCalls } from '../lib/build-wrap.mjs';
import { shellOfTool } from '../lib/shell-segments.mjs';
import { writerId } from '../lib/tool-writes.mjs';
import { subagentId } from '../lib/subagent-id.mjs';
import { triageFooter } from '../lib/block-triage.mjs';
import { checkFault } from '../lib/check-fault.mjs';

const blockText = (resend) => [
  'build-wrap: a cargo build, or a builds --run / --wait, runs under the machine build budget with its writer named (KIT-D135, KIT-T1924).',
  'Resend the call with this prefix already in place (nothing is rewritten for you):',
  '',
  resend,
  '',
].join('\n');

const GIT_BESIDE_ENV = 'The call also holds a git command, and the source-shell-write gate refuses a git call that sits beside an environment change. Send two calls:';

const splitBlockText = ({ build, git }) => [
  'build-wrap: a cargo build, or a builds --run / --wait, runs under the machine build budget with its writer named (KIT-D135, KIT-T1995).',
  GIT_BESIDE_ENV,
  '',
  'Call 1, the build by itself with this prefix already in place (nothing is rewritten for you):',
  '',
  build,
  '',
  'Call 2, the git command by itself, with no prefix:',
  '',
  git,
  '',
].join('\n');

const unsplitBlockText = [
  'build-wrap: a cargo build, or a builds --run / --wait, runs under the machine build budget with its writer named (KIT-D135, KIT-T1995).',
  GIT_BESIDE_ENV,
  'the build by itself with the prefix (export CLAUDE_KIT_BUILD_WRITER and export PATH in front of it), then the git command in its own call with no prefix.',
  '',
].join('\n');

function blockFor(command, tool, writer, cwd) {
  const split = splitGitCalls(command, shellOfTool(tool));
  if (!split) return blockText(shimmedCommand(command, tool, undefined, writer, cwd));
  const build = split.build && shimmedCommand(split.build, tool, undefined, writer, cwd);
  return build && split.git ? splitBlockText({ build, git: split.git }) : unsplitBlockText;
}

try {
  const p = await payload();
  const input = p.tool_input || {};
  const background = input.run_in_background === true || input.run_in_background === 'true';
  const writer = writerId(p.session_id, subagentId(p));
  if (!background && shimmedCommand(input.command, p.tool_name, undefined, writer, p.cwd)) {
    process.stderr.write(`${blockFor(input.command, p.tool_name, writer, p.cwd)}${triageFooter()}`);
    process.exit(2);
  }
} catch (e) {
  checkFault('build-wrap', 'wrap', e);
}
process.exit(0);
