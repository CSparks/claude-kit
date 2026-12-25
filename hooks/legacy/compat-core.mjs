// Host compatibility launcher for plugin hooks.
//
// Claude Code and Codex share the same lifecycle event family, but two wire details
// differ:
//   1. Codex apply_patch reports the whole patch in tool_input.command, while the
//      original Claude hooks expect one tool_input.file_path + content/new_string.
//   2. Codex requires structured stdout for several events where Claude accepts
//      plain hook output.
//
// Every hook is launched through compat-run.mjs, which loads this core from the sealed runtime. Claude payloads/output pass through
// unchanged. Codex is detected by PLUGIN_ROOT, which Codex sets in addition to the
// compatibility CLAUDE_PLUGIN_ROOT variable.

import { existsSync } from 'node:fs';
import { spawnSync } from 'node:child_process';
import { dirname, isAbsolute, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { hookFile } from './lib/hook-file.mjs';
import { excludedAmong } from '../lib/excluded-trees.mjs';
import { hookLimitMs } from '../lib/hook-limits.mjs';
import { recordHeartbeat } from '../lib/gate-heartbeat.mjs';
import { BLOCK_STATUS, noteRefused, recordBlocks, reportHookCrash } from './lib/hook-records.mjs';
import { limitAnswer, timedOut } from './lib/limit-end.mjs';
import { blockedContext, dueNow, isRider, mergeStdout, ridersFor } from './lib/riders.mjs';
import { RULES_APART_ENV, RULES_APART_FLAG } from '../lib/rule-block.mjs';
import { SHELL_GROUP, checksFor } from '../lib/shared-run/shell-checks-list.mjs';

export { reportHookCrash };

// Every hook and every git it starts inherits this: a hook ended at its time limit holds no index lock (KIT-T2232).
process.env.GIT_OPTIONAL_LOCKS = '0';

const MS_PER_SECOND = 1000;
const HERE = dirname(fileURLToPath(import.meta.url));
const CLOSED_SHELL_CHECK = 'hand-write-detect.mjs';
const FILE_PAYLOAD_HOOKS = new Set([
  'pre-write.mjs',
  'lint.mjs',
  'jscpd.mjs',
  'ingest-data.mjs',
]);

// Resolves on end-of-file or a read error (a hook with no stdin runs with {}), or with
// `complete: false` at the limit: the caller's parent is gone or never wrote its payload.
function readStdin(limitMs) {
  return new Promise((resolveRead) => {
    const chunks = [];
    const finish = (complete) => {
      clearTimeout(timer);
      resolveRead({ raw: Buffer.concat(chunks).toString('utf8'), complete });
    };
    const timer = setTimeout(() => finish(false), limitMs);
    process.stdin.on('data', (chunk) => chunks.push(chunk));
    process.stdin.on('end', () => finish(true));
    process.stdin.on('error', () => finish(true));
  });
}

// Where a run's time went, ms; an ended run prints it (lib/limit-end.mjs).
const clock = { boot: 0, payload: 0, hook: 0, hookEnded: 0 };

// An ended pre-write let its write through unjudged: the file is recorded for commit-gate to judge (KIT-T2247).
async function noteUnchecked(scriptName, payloads, results) {
  if (scriptName !== 'pre-write.mjs') return;
  for (const item of payloads.filter((_, i) => timedOut(results[i]))) {
    try {
      const rel = (await import('./lib/unchecked-writes.mjs')).recordUnchecked(item);
      if (rel) process.stderr.write(`compat-run: ${rel} is recorded unchecked; its added lines are judged when it is committed\n`);
    } catch (e) {
      process.stderr.write(`compat-run: the unchecked write could not be recorded: ${e.message}\n`);
    }
  }
}

async function endAtLimit(scriptName, payload, limitMs) {
  const after = clock.hookEnded ? Date.now() - clock.hookEnded : 0;
  const { status, stderr } = await limitAnswer(scriptName, payload, limitMs, { ...clock, after });
  process.stderr.write(stderr);
  process.exit(status);
}

function safeJson(raw) {
  try {
    return JSON.parse(raw);
  } catch {
    return {};
  }
}

function addedContent(block) {
  return block
    .split(/\r?\n/)
    .filter((line) => line.startsWith('+') && !line.startsWith('+++'))
    .map((line) => line.slice(1))
    .join('\n');
}

export function parsePatchFiles(command, cwd = process.cwd()) {
  if (typeof command !== 'string' || !command.includes('*** Begin Patch')) return [];
  const header = /^\*\*\* (Add|Update|Delete) File: (.+?)\r?$/gm;
  const matches = [...command.matchAll(header)];
  const files = [];

  for (let index = 0; index < matches.length; index++) {
    const match = matches[index];
    const start = match.index + match[0].length;
    const end = matches[index + 1]?.index ?? command.indexOf('*** End Patch', start);
    const block = command.slice(start, end === -1 ? command.length : end);
    const rawPath = match[2].trim();
    const move = block.match(/^\*\*\* Move to: (.+?)\r?$/m);
    const paths = move ? [rawPath, move[1].trim()] : [rawPath];
    const content = addedContent(block);

    for (const path of paths) {
      const filePath = isAbsolute(path) ? resolve(path) : resolve(cwd, path);
      files.push({
        operation: match[1].toLowerCase(),
        filePath,
        content,
      });
    }
  }

  const unique = new Map();
  for (const file of files) unique.set(file.filePath.toLowerCase(), file);
  return [...unique.values()];
}

export function codexFilePayloads(payload, scriptName) {
  if (!FILE_PAYLOAD_HOOKS.has(scriptName)) return [payload];
  if (payload?.tool_name !== 'apply_patch') return [payload];
  const command = payload?.tool_input?.command;
  const files = parsePatchFiles(command, payload.cwd || process.cwd());
  if (!files.length) return [payload];

  return files.map((file) => ({
    ...payload,
    tool_input: {
      ...(payload.tool_input && typeof payload.tool_input === 'object' ? payload.tool_input : {}),
      file_path: file.filePath,
      content: file.content,
      new_string: file.content,
      operation: file.operation,
    },
  }));
}

function joinOutput(parts) {
  return parts.map((part) => String(part || '').trim()).filter(Boolean).join('\n');
}

function jsonValue(text) {
  if (!text) return null;
  try {
    return JSON.parse(text);
  } catch {
    return null;
  }
}

export function formatCodexSuccess(event, stdout, stderr) {
  const out = joinOutput(stdout);
  const err = joinOutput(stderr);
  const existingJson = jsonValue(out);
  if (existingJson && !err) return JSON.stringify(existingJson);

  if (event === 'SessionStart' || event === 'UserPromptSubmit') {
    return joinOutput([out, err]);
  }

  if (event === 'PreToolUse' || event === 'PostToolUse') {
    const additionalContext = joinOutput([out, err]);
    if (!additionalContext) return '';
    return JSON.stringify({
      hookSpecificOutput: {
        hookEventName: event,
        additionalContext,
      },
    });
  }

  if (event === 'PreCompact' || event === 'PostCompact') {
    const systemMessage = joinOutput([out, err]);
    return systemMessage ? JSON.stringify({ systemMessage }) : '';
  }

  if (event === 'Stop' || event === 'SubagentStop') {
    if (out) {
      return JSON.stringify({
        decision: 'block',
        reason: out,
        ...(err ? { systemMessage: err } : {}),
      });
    }
    return err ? JSON.stringify({ systemMessage: err }) : '';
  }

  return joinOutput([out, err]);
}

function runHook(scriptPath, payload, timeout) {
  return spawnSync(process.execPath, [scriptPath], {
    cwd: process.cwd(),
    env: process.env,
    input: JSON.stringify(payload),
    encoding: 'utf8',
    timeout,
    killSignal: 'SIGKILL',
  });
}

// Runs the riders that follow `carrier` (lib/riders.mjs) with the carrier's payload; each result is tagged with its script.
function runRiders(payload, carrier) {
  return ridersFor(payload.hook_event_name, carrier)
    .filter((rider) => existsSync(hookFile(rider.script)) && (!rider.everyMs || dueNow(rider.script, rider.everyMs)))
    .map((rider) => rider.script)
    .map((script) => {
      recordHeartbeat(payload, script);
      return { script, result: runHook(hookFile(script), payload, hookLimitMs(script)) };
    });
}

// The hooks.json line of the shell checks: the checks of a shell call share one process (lib/shared-run/run-shared.mjs). For a tool
// that is no shell the line stands for the check that judges every tool, which runs as a line of its own would run it.
async function runGroup(payload, started) {
  const checks = checksFor(payload.hook_event_name, payload.tool_name);
  if (!checks.length) process.exit(0);
  if (checks.length === 1) return runHookLine(checks[0], payload, started);
  const codex = Boolean(process.env.PLUGIN_ROOT);
  const { runShared } = await import('./lib/shared-run/run-shared.mjs');
  const { status, stdout, stderr } = await runShared({ checks, payload, started, spent: clock, codex });
  const shown = codex && status === 0 ? { stdout: formatCodexSuccess(String(payload.hook_event_name || ''), [stdout], [stderr]), stderr: '' } : { stdout, stderr };
  process.stdout.write(shown.stdout);
  process.stderr.write(shown.stderr);
  process.exit(status);
}

export async function main() {
  const scriptName = process.argv[2] || '';
  if (!/^[a-z0-9-]+\.mjs$/.test(scriptName) || scriptName === 'compat-run.mjs' || scriptName === 'compat-core.mjs') {
    process.stderr.write(`invalid hook script: ${scriptName || '(missing)'}\n`);
    process.exit(1);
  }
  const scriptPath = hookFile(scriptName);
  if (![HERE, dirname(HERE)].includes(dirname(scriptPath))) {
    process.stderr.write(`hook script escapes hooks directory: ${scriptName}\n`);
    process.exit(1);
  }

  // hooks.json can name a hook the sealed runtime does not carry yet (wiring edited ahead of the
  // publish): that hook is simply not live yet, so nothing runs and nothing is reported.
  if (!existsSync(scriptPath)) process.exit(0);
  // A rider runs after its carrier (lib/riders.mjs); a wiring line that names it directly adds nothing.
  if (isRider(scriptName)) process.exit(0);
  if (process.argv.includes(RULES_APART_FLAG)) process.env[RULES_APART_ENV] = '1';

  const started = Date.now();
  clock.boot = Math.round(process.uptime() * MS_PER_SECOND);
  // With no payload the group answers as its one check that fails closed.
  const answering = scriptName === SHELL_GROUP ? CLOSED_SHELL_CHECK : scriptName;
  const waitMs = hookLimitMs(answering);
  const { raw, complete } = await readStdin(waitMs);
  if (!complete) await endAtLimit(answering, null, waitMs);
  const payload = safeJson(raw);
  // An excluded tree (KIT-T447) never runs a hook: the session's cwd, the launcher's cwd and
  // the file a tool is about to touch are all checked, and a hit exits silently.
  if (excludedAmong(payload.cwd, process.cwd(), payload?.tool_input?.file_path)) process.exit(0);
  await (scriptName === SHELL_GROUP ? runGroup(payload, started) : runHookLine(scriptName, payload, started));
}

async function runHookLine(scriptName, payload, started) {
  const scriptPath = hookFile(scriptName);
  const limitMs = hookLimitMs(scriptName);
  recordHeartbeat(payload, scriptName);
  const isCodex = Boolean(process.env.PLUGIN_ROOT);
  const payloads = isCodex ? codexFilePayloads(payload, scriptName) : [payload];
  const carried = payloads.map((item) => runHook(scriptPath, item, Math.max(1, limitMs - (Date.now() - started))));
  clock.hookEnded = Date.now();
  clock.hook = clock.hookEnded - started - clock.payload;
  await noteUnchecked(scriptName, payloads, carried);
  await reportHookCrash(scriptName, carried);
  const riders = isCodex ? [] : runRiders(payload, scriptName);
  for (const rider of riders) await reportHookCrash(rider.script, [rider.result]);
  const results = [...carried, ...riders.map((rider) => rider.result)];
  recordBlocks(payload, [...carried.map((result) => ({ script: scriptName, result })), ...riders]);
  if (results.some((result) => result.status === BLOCK_STATUS)) await noteRefused(payload);
  const hung = results.some(timedOut);
  const failed = results.find((result) => !timedOut(result) && (result.error || (result.status ?? 1) !== 0));
  if (hung && !failed) {
    for (const result of results.filter((r) => !timedOut(r))) if (result.stdout) process.stdout.write(result.stdout);
    await endAtLimit(scriptName, payload, limitMs);
  }

  if (!isCodex || failed) {
    const blocked = failed && failed.status === 2;
    const stdouts = results.map((result) => result.stdout);
    if (blocked) process.stdout.write(stdouts.filter(Boolean).join(''));
    else process.stdout.write(mergeStdout(stdouts));
    for (const result of results) if (result.stderr) process.stderr.write(result.stderr);
    const riderText = blocked ? blockedContext(riders.map((rider) => rider.result.stdout)) : '';
    if (riderText) process.stderr.write(`${riderText}\n`);
    if (failed?.error) process.stderr.write(`${failed.error.message}\n`);
    process.exit(failed ? (failed.status ?? 1) : 0);
  }

  const output = formatCodexSuccess(
    String(payload.hook_event_name || ''),
    results.map((result) => result.stdout),
    results.map((result) => result.stderr),
  );
  if (output) process.stdout.write(output);
}

