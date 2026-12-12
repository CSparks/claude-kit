#!/usr/bin/env node
// PreToolUse (Bash|PowerShell) — every Rust build runs under the machine build budget (KIT-D135). A foreground command that
// runs cargo, cargo-nextest or cargo-ndk needs bin/build-shims first on PATH, and a `builds --run` / `builds --wait` needs the
// writer id exported, so the build's hold and the run record name the writer. A call lacking them is BLOCKED once with the exact
// command to resend; a resend that carries the prefix passes untouched. The hook never rewrites a call's input: auto mode's
// classifier gives no verdict on a call a hook changed after review (KIT-T1924, as for Agent calls in KIT-T897).
// Background commands are tagged by row-tag. Fail-open: a throw exits 0.

import { payload } from './lib.mjs';
import { shimmedCommand } from './lib/build-wrap.mjs';
import { writerId } from './lib/tool-writes.mjs';
import { subagentId } from './lib/subagent-id.mjs';
import { triageFooter } from './lib/block-triage.mjs';

const blockText = (resend) => [
  'build-wrap: a cargo build, or a builds --run / --wait, runs under the machine build budget with its writer named (KIT-D135, KIT-T1924).',
  'Resend the call with this prefix already in place (nothing is rewritten for you):',
  '',
  resend,
  '',
].join('\n');

try {
  const p = await payload();
  const input = p.tool_input || {};
  const background = input.run_in_background === true || input.run_in_background === 'true';
  const resend = background ? null : shimmedCommand(input.command, p.tool_name, undefined, writerId(p.session_id, subagentId(p)));
  if (resend) {
    process.stderr.write(`${blockText(resend)}${triageFooter()}`);
    process.exit(2);
  }
} catch { /* fail-open: an unwrapped build still runs */ }
process.exit(0);
