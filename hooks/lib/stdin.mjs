// Hook input: each hook reads its tool payload from stdin once per invocation.
// `payload()` is the normal entry point; it never throws (a missing/malformed
// payload yields {} so a hook fails open).

import { noteTranscript } from './hook-transcript.mjs';
import { setShellCwd } from './paths.mjs';
import { commandCwd } from './shell-cwd.mjs';

const SHELL_TOOLS = new Set(['Bash', 'PowerShell']);

export async function readStdin() {
  const chunks = [];
  try {
    for await (const c of process.stdin) chunks.push(c);
  } catch {
    /* no stdin (e.g. SessionStart) */
  }
  return Buffer.concat(chunks).toString('utf8');
}

/** Points the repo lookup (gitRoot) at the directory a shell payload's command acts in. */
export function useCommandDirectory(p) {
  if (SHELL_TOOLS.has(p?.tool_name) && typeof p.tool_input?.command === 'string') setShellCwd(commandCwd(p.tool_input.command));
}

let received = {};

/** The payload this invocation read, {} before the read (lib/check-fault.mjs tells the event from it). */
export const lastPayload = () => received;

export async function payload() {
  try {
    const p = JSON.parse(await readStdin());
    received = p || {};
    useCommandDirectory(p);
    noteTranscript(p);
    return p;
  } catch {
    return {};
  }
}
