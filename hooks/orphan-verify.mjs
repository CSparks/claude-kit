// orphan-verify.mjs — keep only the never-exited shells that can still be alive (KIT-T834). A task output file without an
// end marker is a candidate, not proof: the harness leaves the marker off a task that failed, was killed with its agent, or
// was forgotten with its session, and TaskStop then answers "No task found" for a row the warning can never clear.
//
//   verifyOrphans(list, { project, procs? }) -> the rows still worth listing, each with `command` filled from the
//       session transcript and its subagent transcripts. A row is dropped when the session transcript holds a finished
//       <task-notification> for it, when its file holds exactly the output of a foreground call those transcripts show
//       returning (begun with the call, not written after it), or when its command is known, the process list was read,
//       and no process carries it.
//       A live match gains { pid, ppid, cmdline }; a row that cannot be checked (no command, no process list) stays with
//       { unverified: true }, so the check fails open, unless its output has been silent for 2 h (presumed dead).
//   finishedTasks(transcriptPath)  -> Set of task ids the harness reported completed / failed / killed / stopped
//   osProcesses()                  -> [{ pid, ppid, cmd }] of the machine, or null when it cannot be read
//   foregroundReturns(transcriptPath) -> the foreground Bash calls a transcript shows returning, with their output
//
// CLAUDE_KIT_TRANSCRIPTS_BASE overrides `~/.claude/projects` (tests).

import { execFileSync } from 'node:child_process';
import { readFileSync, readdirSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { shellCommands, transcriptBase } from './orphan-shells.mjs';

const NOTIFICATION = /<task-id>([a-z0-9]+)<\/task-id>[\s\S]{0,600}?<status>(?:completed|failed|killed|stopped)<\/status>/g;
const UNKNOWN_COMMAND = '(command unknown)';
const AGENT_OUTPUT = /^a[a-z0-9]{8,}\.output$/;
const UNVERIFIED_SILENT_MS = 2 * 60 * 60 * 1000;
const SIGNATURE_TOKENS = 3;
const MIN_TOKEN_CHARS = 8;
const TOKEN_SPLIT = /[\s"'`|&;<>()]+/;
const PROCESS_LIST_TIMEOUT_MS = 15000;
const MOVED = /moved to the background|running in background with ID/;
const CALL_SLACK_MS = 60000;
const FOREGROUND_READ_MAX_BYTES = 4 << 20;
const PS_LIST ='Get-CimInstance Win32_Process | Select-Object ProcessId,ParentProcessId,CommandLine | ConvertTo-Json -Compress';

export function finishedTasks(transcriptPath) {
  try { return new Set([...readFileSync(transcriptPath, 'utf8').matchAll(NOTIFICATION)].map((m) => m[1])); } catch { return new Set(); }
}

export function osProcesses() {
  try {
    if (process.platform === 'win32') {
      const rows = [].concat(JSON.parse(execFileSync('powershell', ['-NoProfile', '-Command', PS_LIST], { encoding: 'utf8', windowsHide: true, timeout: PROCESS_LIST_TIMEOUT_MS, maxBuffer: 1 << 26 })));
      return rows.map((r) => ({ pid: r.ProcessId, ppid: r.ParentProcessId, cmd: String(r.CommandLine || '') }));
    }
    const text = execFileSync('ps', ['-eo', 'pid=,ppid=,args='], { encoding: 'utf8', timeout: PROCESS_LIST_TIMEOUT_MS, maxBuffer: 1 << 26 });
    return text.split('\n').map((l) => /^\s*(\d+)\s+(\d+)\s+(.*)$/.exec(l)).filter(Boolean).map((m) => ({ pid: Number(m[1]), ppid: Number(m[2]), cmd: m[3] }));
  } catch { return null; }
}

// The longest few tokens of a command: quoting differs between the tool call and the process command line, words do not.
const signature = (command) => [...new Set(String(command).split(TOKEN_SPLIT).filter((t) => t.length >= MIN_TOKEN_CHARS))]
  .sort((a, b) => b.length - a.length).slice(0, SIGNATURE_TOKENS);

// The session transcript and the subagent transcripts its tasks folder holds.
function transcriptsOf(transcript, tasksDir) {
  try { return [transcript, ...readdirSync(tasksDir).filter((n) => AGENT_OUTPUT.test(n)).map((n) => join(tasksDir, n))]; } catch { return [transcript]; }
}

function commandsOf(transcripts) {
  const commands = new Map();
  for (const file of transcripts) for (const [id, command] of shellCommands(file)) if (!commands.has(id)) commands.set(id, command);
  return commands;
}

/**
 * Every Bash call a transcript shows returning in the foreground: { startedAt, endedAt, outputs } (outputs: its stdout, and
 * stdout with stderr, trimmed). The harness backs a foreground call with a task output file too and can leave that file
 * behind with no end marker (KIT-T2038); a call moved to the background or started there is never one of these.
 */
export function foregroundReturns(transcriptPath) {
  const starts = new Map();
  const out = [];
  let lines;
  try { lines = readFileSync(transcriptPath, 'utf8').split('\n'); } catch { return out; }
  for (const line of lines) {
    if (!line.includes('"tool_use')) continue;
    let entry;
    try { entry = JSON.parse(line); } catch { continue; }
    for (const block of Array.isArray(entry?.message?.content) ? entry.message.content : []) {
      if (block?.type === 'tool_use' && block.name === 'Bash' && !block.input?.run_in_background) starts.set(block.id, Date.parse(entry.timestamp));
      const result = entry.toolUseResult;
      if (block?.type !== 'tool_result' || !starts.has(block.tool_use_id) || typeof result?.stdout !== 'string' || result.backgroundTaskId) continue;
      if (MOVED.test(JSON.stringify(block.content))) continue;
      const stdout = result.stdout.trim();
      out.push({ startedAt: starts.get(block.tool_use_id), endedAt: Date.parse(entry.timestamp), outputs: [stdout, `${stdout}\n${String(result.stderr || '').trim()}`.trim()] });
    }
  }
  return out;
}

// A row whose file holds exactly what a returned foreground call printed, begun with that call and not written after it.
function returnedInForeground(row, returns) {
  try {
    const st = statSync(row.file);
    if (!st.size || st.size > FOREGROUND_READ_MAX_BYTES) return false;
    const text = readFileSync(row.file, 'utf8').trim();
    const started = Math.min(st.birthtimeMs || st.mtimeMs, st.mtimeMs);
    return Boolean(text) && returns.some((r) => r.outputs.includes(text) && started >= r.startedAt - CALL_SLACK_MS && started <= r.endedAt
      && st.mtimeMs <= r.endedAt + CALL_SLACK_MS);
  } catch {
    return false;
  }
}

// A row nothing can check stays listed while its output is recent; one silent for UNVERIFIED_SILENT_MS is presumed dead.
function keepUnverified(kept, row, command, now) {
  let silentMs = 0;
  try { silentMs = now - statSync(row.file).mtimeMs; } catch { /* unreadable: keep it */ }
  if (silentMs < UNVERIFIED_SILENT_MS) kept.push({ ...row, command, unverified: true });
}

export function verifyOrphans(list, { project, procs = osProcesses, now = Date.now() } = {}) {
  const bySession = new Map();
  for (const row of list) bySession.set(row.session, [...(bySession.get(row.session) || []), row]);
  const kept = [];
  let processes;
  for (const [session, rows] of bySession) {
    const transcript = join(transcriptBase(), project, `${session}.jsonl`);
    const finished = finishedTasks(transcript);
    const transcripts = transcriptsOf(transcript, rows[0].tasksDir);
    const commands = commandsOf(transcripts);
    let returns;
    for (const row of rows) {
      if (finished.has(row.id)) continue;
      if (returnedInForeground(row, returns ??= transcripts.flatMap(foregroundReturns))) continue;
      const command = row.command !== UNKNOWN_COMMAND ? row.command : commands.get(row.id) || UNKNOWN_COMMAND;
      const tokens = command === UNKNOWN_COMMAND ? [] : signature(command);
      if (!tokens.length) { keepUnverified(kept, row, command, now); continue; }
      if (processes === undefined) processes = procs();
      if (!processes) { keepUnverified(kept, row, command, now); continue; }
      const live = processes.find((p) => p.pid !== process.pid && tokens.every((t) => p.cmd.includes(t)));
      if (live) kept.push({ ...row, command, pid: live.pid, ppid: live.ppid, cmdline: live.cmd });
    }
  }
  return kept.sort((a, b) => b.ageMin - a.ageMin);
}
