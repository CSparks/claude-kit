#!/usr/bin/env node
// PreToolUse (Read|Bash|PowerShell) — the WAIT-POLL gate (KIT-T355). Cost is per tool call
// (each call re-sends the transcript), so an agent that waits on a build by re-reading a
// background-task output file or by looping sleep/check burns hundreds of thousands of tokens
// while nothing changes. The rule lives in docs/wait-rule.md; this hook enforces it.
//
// Offences, counted per session:
//   - a Read or cat/tail/head/Get-Content of the SAME background-task output file more than twice
//   - a Bash command that sleeps (sleep / Start-Sleep / until…do sleep) around a check of a
//     build or output file
// A read of a FINISHED task output (its exit marker is present) never counts, and each subagent has its own count, not the session's.
// A main-thread loop checking only target/broker/finished.log is not an offence (KIT-D149).
// Offences 1 and 2 WARN (stderr, exit 0); the 3rd and every later one BLOCKS (exit 2).
// Check-id: wait-poll (path glob subject: the output file, or the cwd for a sleep loop).
// No-ops on unadopted repos. Fail-open on any error.

import { readTurnState, writeTurnState, payload, gitRoot, adopted, pathExcluded, markerExcludedLines, excludeFooter } from '../lib.mjs';
import { withoutDataSegmentArguments } from '../lib/command-leads.mjs';
import { segments, toPath } from '../lib/shell-segments.mjs';
import { exited } from '../orphan-shells.mjs';
import { subagentId } from '../lib/subagent-id.mjs';
import { checkFault } from '../lib/check-fault.mjs';
import { HARNESS_FOREGROUND_S, MAX_FOREGROUND_WAIT_S } from '../../scripts/broker/wait-limits.mjs';

const CHECK_ID = 'wait-poll';
const FREE_READS = 2;
const BLOCK_AT = 3;

const TASK_OUTPUT = /\.output$/i;
const BUILD_FILE = /\.output\b|\.log\b|[\\/]tasks[\\/]|\btarget[\\/]|\bbuild[\\/]|\bnpm-debug|\.out\b/i;
const FINISH_LOG = /target[\\/]broker[\\/]finished\.log/gi;
const READ_CMD =/^(?:cat|tail|head|type|get-content|gc|less|more)$/i;
// A sleep in command position: at a line start, after ; & | ( {, or after the keyword do, then or else (KIT-T1738).
const SLEEP_CMD = /(?:^|[;&|({]|\b(?:do|then|else)\s)\s*(?:sleep|start-sleep)\b/im;
const CHECK_CMD = /\b(?:tail|cat|head|ls|stat|wc|grep|get-content|gc|test|type)\b|\[\s+(?:!\s+)?-[fsde]\b|\btest-path\b/i;

const norm = (p) => toPath(p).replace(/\\/g, '/');

// With ambiguous quoting every task-output path in a command that holds a read command counts as read.
function rawOutputReads(command) {
  const words = command.split(/[\s'"`;|&()<>]+/).filter(Boolean);
  if (!words.some((w) => READ_CMD.test(w))) return [];
  return [...new Set(words.filter((w) => TASK_OUTPUT.test(w)).map(norm))];
}

function outputReads(toolName, input) {
  if (/^read$/i.test(toolName || '')) {
    const f = input.file_path || '';
    return TASK_OUTPUT.test(f) ? [norm(f)] : [];
  }
  const files = new Set();
  const parts = segments(input.command || '');
  if (parts.ambiguous) return rawOutputReads(input.command || '');
  for (const seg of parts) {
    const words = seg.text.trim().split(/\s+/).filter(Boolean);
    if (!words.length || !READ_CMD.test(words[0])) continue;
    for (const w of words.slice(1)) if (!w.startsWith('-') && TASK_OUTPUT.test(w.replace(/^["']|["']$/g, ''))) files.add(norm(w));
  }
  return [...files];
}

// The main thread resumes a finished agent from the broker's finish log (KIT-D149), so a loop that checks only that log is
// no poll of a build; a subagent never waits on it.
function isSleepLoop(shell, { mainThread = false } = {}) {
  const command = withoutDataSegmentArguments(shell);
  if (!SLEEP_CMD.test(command)) return false;
  const rest = command.replace(/(?:sleep|start-sleep)\s+[\w.:]+/gi, ' ');
  const checked = mainThread ? rest.replace(FINISH_LOG, ' ') : rest;
  return BUILD_FILE.test(checked) && CHECK_CMD.test(checked);
}

// A finished task's output cannot change: reading it again is not polling.
const finished = (f) => { try { return exited(f); } catch { return false; } };

const trunc = (s) => (s.length > 100 ? s.slice(0, 97) + '...' : s);

function message(n, what) {
  const head = n >= BLOCK_AT ? `BLOCKED (offence ${n}): polling a build instead of waiting once.` : `WARNING (offence ${n} of ${BLOCK_AT - 1} allowed): polling a build.`;
  return [
    '',
    head,
    `  ${what}`,
    '',
    'Every tool call re-sends the whole transcript; waiting by polling costs hundreds of thousands of tokens (KIT-T355).',
    'Rule (docs/wait-rule.md):',
    '  - Run a long build/test in ONE foreground Bash call within the broker-wait-gate timeout ceiling (KIT-D104).',
    `    The harness moves any foreground call to the background at ${HARNESS_FOREGROUND_S} s whatever its timeout. A subagent never backgrounds a`,
    `    build to wait on it; one that cannot finish in about ${MAX_FOREGROUND_WAIT_S} s is scoped down, else a Handoff block in the ticket Notes`,
    '    names the exact command and the agent ends (the orchestrator runs it and resumes it).',
    '  - A probe capture or census that outlasts one foreground call: `builds --run "<command>" --out <file>` runs it once in a',
    '    process that outlives your turn, waits once in the same call, and names its end in target/broker/finished.log (KIT-T1283).',
    '  - The end of a broker run or agent is one line in target/broker/finished.log. The main thread waits for it with ONE Monitor:',
    '    `tail -F target/broker/finished.log | grep --line-buffered <run or agent id>`; a subagent never waits on it (Handoff, end).',
    '  - A call the harness already moved to the background: Read its output file at most once, never sleep, poll or wait on',
    '    it; a subagent writes the Handoff block and ends, the main thread reads the one finish notice.',
    '  - Pipe the output through a filter keeping only failures, panics, assertion lines and the `test result` totals.',
    '  - Never poll an output file, never sleep-loop, never re-run a whole suite to see one test: run that test by name.',
    '',
  ].join('\n');
}

try {
  const p = await payload();
  const input = p.tool_input || {};
  const root = gitRoot();
  if (!adopted(root)) process.exit(0);

  const command = input.command || '';
  const marks = markerExcludedLines(command, CHECK_ID);
  if (marks.wholeFile || marks.lines.size) process.exit(0);

  const slot = `waitpoll-${String(subagentId(p) || p.session_id || 'nosession').replace(/[^\w-]/g, '_')}`;
  const state = readTurnState(root, slot) || { reads: {}, offences: 0 };
  const events = [];

  for (const f of outputReads(p.tool_name, input)) {
    if (pathExcluded(root, CHECK_ID, f) || finished(f)) continue;
    state.reads[f] = (state.reads[f] || 0) + 1;
    if (state.reads[f] > FREE_READS) events.push(`read #${state.reads[f]} of ${f}`);
  }
  if (command && !pathExcluded(root, CHECK_ID, process.cwd()) && isSleepLoop(command, { mainThread: !subagentId(p) })) events.push(`sleep/check loop: ${trunc(command)}`);

  let blocked = false;
  for (const what of events) {
    state.offences += 1;
    const text = message(state.offences, what);
    if (state.offences >= BLOCK_AT) { process.stderr.write(text + excludeFooter(CHECK_ID)); blocked = true; break; }
    process.stderr.write(text);
  }
  writeTurnState(root, state, slot);
  process.exit(blocked ? 2 : 0);
} catch (e) {
  checkFault('wait-poll', CHECK_ID, e);
  process.exit(0);
}
