// run-shared — the launcher's run of the shell checks of one call (KIT-T2257): the checks of the event (shell-checks-list.mjs) and
// the riders of each (lib/riders.mjs) go through one shared process (lanes.mjs), each is recorded as a hook of its own, and their
// results become the one answer of the hooks.json line (merge.mjs).
//
//   runShared({ checks, payload, started, spent, codex, hooksDir }) -> Promise<{ status, stdout, stderr }>
//     checks: the check scripts of this call; started: when the launcher began; spent: { boot, payload } ms before the checks
//
// Switched back (runsApart), or for a check no shared process could take, the check runs through the launcher line it had of its
// own, which does its own records and riders. A fault of the shared run itself is filed and sends every check that way.

import { spawn } from 'node:child_process';
import { existsSync } from 'node:fs';
import { join } from 'node:path';
import { recordHeartbeat } from '../gate-heartbeat.mjs';
import { hookLimitMs } from '../hook-limits.mjs';
import { BLOCK_STATUS, noteRefused, recordBlocks, reportHookCrash } from '../hook-records.mjs';
import { limitAnswer, timedOut } from '../limit-end.mjs';
import { dueNow, ridersFor } from '../riders.mjs';
import { runInLanes } from './lanes.mjs';
import { mergeResults } from './merge.mjs';
import { SHELL_GROUP, runsApart } from './shell-checks-list.mjs';

const LAUNCHER = 'compat-run.mjs';
// Every check is over before the harness ends the line ("timeout" of the group lines in hooks.json, 150 s).
export const GROUP_LIMIT_MS = 140000;

function runAlone(script, { input, payload, spent, hooksDir, endBy }) {
  const started = Date.now();
  return new Promise((resolve) => {
    const child = spawn(process.execPath, [join(hooksDir, LAUNCHER), script], { cwd: process.cwd(), env: process.env, stdio: ['pipe', 'pipe', 'pipe'], timeout: Math.max(1, endBy - Date.now()), killSignal: 'SIGKILL', windowsHide: true });
    const text = { stdout: '', stderr: '' };
    for (const name of Object.keys(text)) {
      child[name].setEncoding('utf8');
      child[name].on('data', (chunk) => { text[name] += chunk; });
    }
    child.stdin.on('error', () => { /* a launcher that is gone shows in its status */ });
    child.on('error', (error) => resolve({ script, status: null, ...text, error }));
    child.on('close', async (status) => {
      const ended = status === null && Date.now() >= endBy;
      resolve({ script, status, ...text, ...(ended ? await limitAnswer(script, payload, GROUP_LIMIT_MS, { ...spent, hook: Date.now() - started, after: 0 }) : {}) });
    });
    child.stdin.end(input);
  });
}

// A check with the riders due after it, as rows in the order their texts are printed.
const withRiders = (event, hooksDir, riders) => (script) => [
  { script },
  ...riders.filter((r) => r.event === event && r.carrier === script && existsSync(join(hooksDir, r.script)) && (!r.everyMs || dueNow(r.script, r.everyMs)))
    .map((r) => ({ script: r.script, rider: script })),
];

export async function runShared({ checks, payload, started, spent, codex, hooksDir }) {
  const input = JSON.stringify(payload);
  const endBy = started + GROUP_LIMIT_MS;
  const present = checks.filter((script) => existsSync(join(hooksDir, script)));
  const alone = (script) => runAlone(script, { input, payload, spent, hooksDir, endBy });
  const apart = async () => mergeResults(await Promise.all(present.map(alone)), payload.tool_input);
  if (runsApart()) return apart();
  try {
    const fault = new Promise((_, reject) => { process.once('uncaughtException', reject); });
    return await Promise.race([together({ present, payload, input, endBy, spent, codex, hooksDir, alone }), fault]);
  } catch (error) {
    await reportHookCrash(SHELL_GROUP, [{ error }]);
    return apart();
  }
}

async function together({ present, payload, input, endBy, spent, codex, hooksDir, alone }) {
  const event = payload.hook_event_name;
  const riders = codex ? [] : present.flatMap((script) => ridersFor(event, script));
  const rows = present.flatMap(withRiders(event, hooksDir, riders));
  for (const { script } of rows) recordHeartbeat(payload, script);
  const ran = await runInLanes(
    rows.map(({ script }) => ({ file: join(hooksDir, script), limitMs: hookLimitMs(script) })),
    { input, laneFile: join(hooksDir, SHELL_GROUP), endBy },
  );
  const judged = rows.map((row, i) => ({ ...row, result: ran[i] })).filter(({ result }) => !result.unstarted);
  const unstarted = rows.filter((row, i) => ran[i].unstarted && !row.rider);

  for (const { script, result } of judged) await reportHookCrash(script, [result]);
  recordBlocks(payload, judged);
  if (judged.some(({ result }) => result.status === BLOCK_STATUS)) await noteRefused(payload);

  const answers = new Map();
  for (const { script, rider, result } of judged) {
    const ended = timedOut(result) ? await limitAnswer(script, payload, hookLimitMs(script), { ...spent, hook: result.ms, after: 0 }) : {};
    answers.set(script, { script, rider, ...(timedOut(result) ? { stdout: '' } : result), ...ended });
  }
  for (const result of await Promise.all(unstarted.map(({ script }) => alone(script)))) answers.set(result.script, result);
  return mergeResults(rows.map(({ script }) => answers.get(script)).filter(Boolean), payload.tool_input);
}
