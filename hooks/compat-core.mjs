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
import { basename, dirname, isAbsolute, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { excludedAmong } from './lib/excluded-trees.mjs';
import { failsClosed, hookLimitMs } from './lib/hook-limits.mjs';
import { checkIdOf } from './lib/blocks-hit.mjs';
import { recordHeartbeat } from './lib/gate-heartbeat.mjs';
import { readEvents, recordBlock } from './lib/gate-strictness.mjs';
import { subagentLead } from './lib/refused-habits.mjs';
import { subagentId } from './lib/subagent-id.mjs';
import { blockedContext, dueNow, isRider, mergeStdout, ridersFor } from './lib/riders.mjs';
import { RULES_APART_ENV, RULES_APART_FLAG } from './lib/rule-block.mjs';

// Every hook and every git it starts inherits this: a hook ended at its time limit holds no index lock (KIT-T2232).
process.env.GIT_OPTIONAL_LOCKS = '0';

const MICROS_PER_MS = 1000;
const MS_PER_SECOND = 1000;
const HERE = dirname(fileURLToPath(import.meta.url));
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

// Where an ended run's time went, ms: node and imports before main, the payload read, the hook itself; what is left
// after the kill is printed as `after` (KIT-T2254). The transcript keeps the line.
const clock = { boot: 0, payload: 0, hook: 0, hookEnded: 0 };

function failOpen(scriptName, limitMs) {
  const cpuMs = Math.round((process.cpuUsage().user + process.cpuUsage().system) / MICROS_PER_MS);
  const after = clock.hookEnded ? Date.now() - clock.hookEnded : 0;
  process.stderr.write(`compat-run: ${scriptName} passed its ${limitMs} ms limit and was ended; failing open (launcher cpu ${cpuMs} ms; boot ${clock.boot}, payload ${clock.payload}, hook ${clock.hook}, after ${after} ms)\n`);
  process.exit(0);
}

const timedOut = (result) => result.error?.code === 'ETIMEDOUT';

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

// A hook that fails closed refuses at its limit when what it left unjudged could have mattered; every other one fails open.
async function endAtLimit(scriptName, payload, limitMs) {
  if (failsClosed(scriptName)) {
    const { timeoutRefusal } = await import('./lib/hand-write-timeout.mjs');
    const refusal = timeoutRefusal(payload);
    if (refusal) {
      process.stderr.write(refusal);
      process.exit(2);
    }
  }
  failOpen(scriptName, limitMs);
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

// A hook that crashed (exit other than 0 allow / 2 block) or announced it failed open is a kit
// bug: file it as a deduped ticket (KIT-T286). Best-effort — never changes the hook's outcome.
export async function reportHookCrash(scriptName, results) {
  try {
    const bad = results.find((r) => r.error || ![0, 2].includes(r.status ?? 1) || /failing open/.test(r.stderr || ''));
    if (!bad) return;
    const { fileKitBug } = await import('../scripts/kit-bug.mjs');
    const detail = (bad.error && bad.error.message) || String(bad.stderr || '').trim().split('\n').slice(0, 3).join(' | ');
    fileKitBug({ shape: `hook-error:${scriptName}`, title: `hook ${scriptName} crashed or failed open`, detail, project: basename(process.cwd()) });
  } catch {
    /* reporting is best-effort */
  }
}

// Records each hook block (exit 2) with the check id its message names, falling back to the script name (KIT-D190), and
// leads a subagent's repeat refusal with the habit's replacement (KIT-T1720). Best-effort — never changes the hook's outcome.
function recordBlocks(payload, ran) {
  try {
    for (const { script, result } of ran) {
      if (result.status !== 2) continue;
      const stderr = String(result.stderr || '');
      const line = stderr.split('\n').find((l) => /\bBLOCKED\b/.test(l)) || stderr.trim().split('\n')[0] || '';
      const refusal = { session: payload.session_id, agent: subagentId(payload), check: checkIdOf(stderr, script.replace(/\.mjs$/, '')) };
      const lead = refusal.agent ? subagentLead(readEvents(), refusal) : '';
      recordBlock({ ...refusal, project: basename(payload.cwd || process.cwd()), line });
      if (lead) result.stderr = `${lead}\n${stderr}`;
    }
  } catch {
    /* recording is best-effort */
  }
}

// A blocked PreToolUse shell call never runs: the hand-write ledger forgets its snapshot (lib/refused-call.mjs, KIT-T1961). Best-effort.
const BLOCK_STATUS = 2;
async function noteRefused(payload) {
  try {
    (await import('./lib/refused-call.mjs')).noteRefusedCall(payload);
  } catch {
    /* noting is best-effort */
  }
}

// Runs the riders that follow `carrier` (lib/riders.mjs) with the carrier's payload; each result is tagged with its script.
function runRiders(payload, carrier) {
  return ridersFor(payload.hook_event_name, carrier)
    .filter((rider) => existsSync(resolve(HERE, rider.script)) && (!rider.everyMs || dueNow(rider.script, rider.everyMs)))
    .map((rider) => rider.script)
    .map((script) => {
      recordHeartbeat(payload, script);
      return { script, result: runHook(resolve(HERE, script), payload, hookLimitMs(script)) };
    });
}

export async function main() {
  const scriptName = process.argv[2] || '';
  if (!/^[a-z0-9-]+\.mjs$/.test(scriptName) || scriptName === 'compat-run.mjs' || scriptName === 'compat-core.mjs') {
    process.stderr.write(`invalid hook script: ${scriptName || '(missing)'}\n`);
    process.exit(1);
  }
  const scriptPath = resolve(HERE, scriptName);
  if (dirname(scriptPath) !== HERE) {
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
  const limitMs = hookLimitMs(scriptName);
  const { raw, complete } = await readStdin(limitMs);
  if (!complete) await endAtLimit(scriptName, null, limitMs);
  const payload = safeJson(raw);
  // An excluded tree (KIT-T447) never runs a hook: the session's cwd, the launcher's cwd and
  // the file a tool is about to touch are all checked, and a hit exits silently.
  if (excludedAmong(payload.cwd, process.cwd(), payload?.tool_input?.file_path)) process.exit(0);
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

