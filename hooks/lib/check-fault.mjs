// check-fault — a hook check that throws is skipped, never silently (KIT-T2217, KIT-T2218): refusing would stop every
// call on the machine, the one that repairs the check included, so the call goes on and the fault is shown and filed.
//
//   checkFault(gate, check, error) -> at exit: one kit ticket per gate and check, and the check and the error told to
//     the agent: stderr when the call is blocked, additionalContext when it is allowed, and for an event with no such
//     channel (a stop, a compaction) a notice the next prompt carries (check-fault-notice.mjs)
//   takePendingFaults(session) -> the notices held for this session, removed
//   CONTEXT_EVENTS -> the hook events whose additionalContext reaches the agent

import { appendFileSync, mkdirSync, readFileSync, rmSync } from 'node:fs';
import { spawnSync } from 'node:child_process';
import { homedir } from 'node:os';
import { basename, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { isExitSignal } from './exit-signal.mjs';
import { lastPayload } from './stdin.mjs';

export const CONTEXT_EVENTS = new Set(['PreToolUse', 'PostToolUse', 'PostToolUseFailure', 'UserPromptSubmit', 'SessionStart', 'SubagentStart']);

const FILER = fileURLToPath(new URL('./check-fault-file.mjs', import.meta.url));
// The whole filing stays well inside the shortest hook limit (lib/hook-limits.mjs DEFAULT_LIMIT_MS).
const FILE_LIMIT_MS = 5000;
const BLOCK_STATUS = 2;
const STACK_LINES = 4;

const faults = [];
let held = '';

const pendingDir = () => join(process.env.CLAUDE_HOME || join(homedir(), '.claude'), 'claude-kit-check-faults');
const pendingFile = (session) => join(pendingDir(), `${String(session).replace(/[^\w-]/g, '_')}.jsonl`);
const messageOf = (error) => String((error && error.message) || error).split('\n')[0];
const nameOf = (error) => (error && error.name) || 'Error';

const ticketOf = ({ gate, check, error }) => ({
  shape: `gate-check-error:${gate}:${check}`,
  title: `${gate} check ${check} threw and was skipped: ${messageOf(error)}`,
  detail: String((error && error.stack) || error).split('\n').slice(0, STACK_LINES).join('\n'),
  project: basename(process.cwd()),
});

// One filer process for every fault of this run: the ids come back one per line, in order.
function fileAll() {
  const ran = spawnSync(process.execPath, [FILER], { input: JSON.stringify(faults.map(ticketOf)), encoding: 'utf8', timeout: FILE_LIMIT_MS, windowsHide: true });
  return String(ran.stdout || '').split('\n');
}

const described = ({ gate, check, error }, id) =>
  `KIT FAULT (${gate}): the ${check} check threw and was SKIPPED, so this call was not judged by it: ${nameOf(error)}: ${messageOf(error)}. ` +
  `${id ? `Filed in the kit store as ${id}; report it to the coordinator.` : 'Nothing could be filed: report it to the coordinator.'}`;

// The hook's own stdout with the fault text added: one JSON object stays one object.
function withContext(output, event, text) {
  if (!output.trim()) return JSON.stringify({ hookSpecificOutput: { hookEventName: event, additionalContext: text } });
  try {
    const value = JSON.parse(output);
    const own = value.hookSpecificOutput || { hookEventName: event };
    value.hookSpecificOutput = { ...own, additionalContext: [own.additionalContext, text].filter(Boolean).join('\n') };
    return JSON.stringify(value);
  } catch {
    return `${output.replace(/\n?$/, '\n')}${text}\n`;
  }
}

function hold(session, text) {
  if (!session) return;
  try {
    mkdirSync(pendingDir(), { recursive: true });
    appendFileSync(pendingFile(session), `${JSON.stringify(text)}\n`);
  } catch {
    process.stderr.write('check-fault: the notice for the next prompt could not be kept\n');
  }
}

function announce(write, writtenBefore) {
  return (code) => {
    process.stdout.write = write;
    const ids = fileAll();
    const text = faults.map((fault, i) => described(fault, ids[i])).join('\n');
    process.stderr.write(`${text}\n`);
    const p = lastPayload();
    const event = p.hook_event_name || 'PreToolUse';
    const open = code === 0 && CONTEXT_EVENTS.has(event) && !writtenBefore;
    if (open) process.stdout.write(withContext(held, event, text));
    else if (held) process.stdout.write(held);
    if (!open && code !== BLOCK_STATUS) hold(p.session_id, text);
    // The next check of a shared process starts with no fault of this one.
    faults.length = 0;
    held = '';
  };
}

export function checkFault(gate, check, error) {
  // An exit inside a check's own try is no fault: it ends the check (lib/exit-signal.mjs).
  if (isExitSignal(error)) throw error;
  if (!faults.length) {
    const write = process.stdout.write;
    const writtenBefore = process.stdout.bytesWritten > 0;
    // Output after the fault is held so the notice joins it rather than following it.
    process.stdout.write = (chunk, ...rest) => {
      held += chunk;
      const done = rest.find((r) => typeof r === 'function');
      if (done) process.nextTick(done);
      return true;
    };
    process.once('exit', announce(write.bind(process.stdout), writtenBefore));
  }
  faults.push({ gate, check, error });
}

export function takePendingFaults(session) {
  if (!session) return [];
  try {
    const rows = readFileSync(pendingFile(session), 'utf8').split('\n').filter(Boolean).map((line) => JSON.parse(line));
    rmSync(pendingFile(session), { force: true });
    return [...new Set(rows)];
  } catch {
    return [];
  }
}
