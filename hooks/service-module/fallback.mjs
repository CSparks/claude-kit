#!/usr/bin/env node
// Answers one event with the JavaScript hooks when the hook service does not: runs each hook of served.json that the event
// reaches through compat-run.mjs, as hooks.json lines would, and prints `{ status, stdout, stderr }`, their answers merged.
// stdin: the event's payload. A gating event is refused when it cannot be read or a hook gives no answer.

import { spawn } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

import { mergeResults } from '../lib/shared-run/merge.mjs';

const HERE = dirname(fileURLToPath(import.meta.url));
const LAUNCHER = join(HERE, '..', 'compat-run.mjs');
const HOOK_WAIT_MS = 240_000;
const REFUSED = 2;
const GATES = new Set(['PreToolUse', 'Stop', 'SubagentStop']);

const refusal = (why) => ({
  status: REFUSED,
  stdout: '',
  stderr: `\nBLOCKED: the JavaScript hooks could not judge this event (check-id hook-input): ${why}.\nTry once more; if it repeats, report it to the coordinator.\n`,
});

/** The hooks a payload reaches; a matcher is the whole tool name, `*` or a regular expression. */
export function hooksFor(payload, served) {
  const reaches = ({ matcher }) => !matcher || matcher === '*' || new RegExp(`^(?:${matcher})$`).test(payload.tool_name ?? '');
  return served.filter((row) => row.event === payload.hook_event_name && reaches(row));
}

function run({ event, script, args }, raw, cwd) {
  return new Promise((settle) => {
    const child = spawn(process.execPath, [LAUNCHER, script, ...args], { cwd, timeout: HOOK_WAIT_MS, windowsHide: true });
    let [stdout, stderr] = ['', ''];
    child.stdout.setEncoding('utf8').on('data', (text) => (stdout += text));
    child.stderr.setEncoding('utf8').on('data', (text) => (stderr += text));
    const none = (why) => settle({ script, ...(GATES.has(event) ? refusal(`${script} ${why}`) : { status: 1, stdout: '', stderr: `${script} ${why}\n` }) });
    child.on('error', (error) => none(`did not start: ${error.message}`));
    child.on('close', (status, signal) => (status === null ? none(`was ended by ${signal}`) : settle({ script, status, stdout, stderr })));
    child.stdin.on('error', () => {});
    child.stdin.end(raw);
  });
}

async function answer(raw) {
  const payload = JSON.parse(raw);
  const served = JSON.parse(readFileSync(join(HERE, 'served.json'), 'utf8'));
  const hooks = hooksFor(payload, served);
  if (!hooks.length) throw new Error(`no hook is served for ${payload.hook_event_name}`);
  const rows = await Promise.all(hooks.map((hook) => run(hook, raw, payload.cwd)));
  return mergeResults(rows, payload.tool_input);
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  const done = await answer(readFileSync(0, 'utf8')).catch((error) => refusal(error.message));
  process.stdout.write(JSON.stringify(done));
}
