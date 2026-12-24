#!/usr/bin/env node
// PreToolUse, PostToolUse and PostToolUseFailure (Bash|PowerShell) — the shared process of the shell checks, a lane (KIT-T2257).
// hooks.json names this file; the launcher (compat-core.mjs) does the call's bookkeeping, starts this process and hands it one check
// at a time (lib/shared-run/lanes.mjs), so a check that stalls costs only itself.
//
// Read from stdin, one JSON text per line: first { input }, the payload text every check reads; then { run: <file> } per check.
// Written to stdout, one JSON text per line: { ready: true }, then { status, stdout, stderr } per check. Ends when stdin ends.

import { writeSync } from 'node:fs';
import { createInterface } from 'node:readline';
import { openSandbox, runCheck } from './lib/shared-run/check-sandbox.mjs';

const STDOUT_FD = 1;
const requests = process.stdin;
const lines = createInterface({ input: requests });
const leave = process.exit.bind(process, 0);

// The line is written in full before the next check can block this process.
function say(message) {
  const bytes = Buffer.from(`${JSON.stringify(message)}\n`);
  for (let at = 0; at < bytes.length;) at += writeSync(STDOUT_FD, bytes, at);
}

openSandbox();
let input = null;
say({ ready: true });
lines.on('line', async (line) => {
  const message = JSON.parse(line);
  if (!message.run) {
    input = message.input;
    return;
  }
  // While a check runs, this process waits for nothing else, so a check that just runs out of work is seen to end.
  requests.unref();
  const result = await runCheck(message.run, input);
  requests.ref();
  say(result);
});
lines.on('close', leave);
