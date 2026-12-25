// hook-records — what the launcher keeps of the hooks it ran (compat-core.mjs, shared-run/run-shared.mjs). Every function is
// best-effort: none changes a hook's outcome.
//
//   reportHookCrash(script, results)  files a hook that crashed or announced it failed open as one deduped kit ticket (KIT-T286)
//   recordBlocks(payload, ran)        ran: [{ script, result }]; records each refusal with the check id its message names, falling
//                                     back to the script name (KIT-D190), and leads a subagent's repeat refusal with the habit's
//                                     replacement (KIT-T1720), written into result.stderr
//   noteRefused(payload)              a refused shell call never runs: the hand-write ledger forgets its snapshot (KIT-T1961)

import { basename } from 'node:path';
import { checkIdOf } from './blocks-hit.mjs';
import { readEvents, recordBlock } from '../../lib/gate-strictness.mjs';
import { subagentLead } from './refused-habits.mjs';
import { subagentId } from '../../lib/subagent-id.mjs';

export const BLOCK_STATUS = 2;
const STDERR_LINES = 3;

export async function reportHookCrash(scriptName, results) {
  try {
    const bad = results.find((r) => r.error || ![0, BLOCK_STATUS].includes(r.status ?? 1) || /failing open/.test(r.stderr || ''));
    if (!bad) return;
    const { fileKitBug } = await import('../../../scripts/kit-bug.mjs');
    const detail = (bad.error && bad.error.message) || String(bad.stderr || '').trim().split('\n').slice(0, STDERR_LINES).join(' | ');
    fileKitBug({ shape: `hook-error:${scriptName}`, title: `hook ${scriptName} crashed or failed open`, detail, project: basename(process.cwd()) });
  } catch {
    /* reporting is best-effort */
  }
}

export function recordBlocks(payload, ran) {
  try {
    for (const { script, result } of ran) {
      if (result.status !== BLOCK_STATUS) continue;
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

export async function noteRefused(payload) {
  try {
    (await import('./refused-call.mjs')).noteRefusedCall(payload);
  } catch {
    /* noting is best-effort */
  }
}
