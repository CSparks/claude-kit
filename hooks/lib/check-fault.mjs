// check-fault — a gate check that throws is skipped, never silently (KIT-T2217): refusing would stop every commit on the
// machine, the one that repairs the check included, so the call goes on and the fault is shown and filed.
//
//   await checkFault(gate, check, error) -> files one kit ticket per gate and check, and at exit names the check and the
//     error to the agent: additionalContext when the call is allowed, stderr when another check blocks it

import { basename } from 'node:path';

const faults = [];
const STACK_LINES = 4;

const messageOf = (error) => String((error && error.message) || error).split('\n')[0];
const nameOf = (error) => (error && error.name) || 'Error';

function announce(code) {
  const text = faults.join('\n');
  if (code === 0) process.stdout.write(JSON.stringify({ hookSpecificOutput: { hookEventName: 'PreToolUse', additionalContext: text } }));
  process.stderr.write(`${text}\n`);
}

async function file(gate, check, error) {
  try {
    const { fileKitBug } = await import('../../scripts/kit-bug.mjs');
    return fileKitBug({
      shape: `gate-check-error:${gate}:${check}`,
      title: `${gate} check ${check} threw and was skipped: ${messageOf(error)}`,
      detail: String((error && error.stack) || error).split('\n').slice(0, STACK_LINES).join('\n'),
      project: basename(process.cwd()),
    });
  } catch {
    return null;
  }
}

export async function checkFault(gate, check, error) {
  const filed = await file(gate, check, error);
  if (!faults.length) process.once('exit', announce);
  faults.push(`KIT FAULT (${gate}): the ${check} check threw and was SKIPPED, so this call was not judged by it: ${nameOf(error)}: ${messageOf(error)}. ` +
    `${filed?.id ? `Filed in the kit store as ${filed.id}; report it to the coordinator.` : 'Nothing could be filed: report it to the coordinator.'}`);
}
