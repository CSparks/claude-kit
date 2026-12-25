// limit-end — what the launcher answers for a hook it ended at its time limit (lib/hook-limits.mjs). A hook that fails closed
// refuses when what it left unjudged could have mattered; every other one lets the call through and says where its time went, in
// ms: node and imports before main, the payload read, the hook itself, what is left after the kill (KIT-T2254). The transcript
// keeps the line.
//
//   timedOut(result)                                       -> true for a result ended at its limit
//   limitAnswer(script, payload | null, limitMs, spent)    -> { status, stderr }; spent: { boot, payload, hook, after }

import { failsClosed } from '../../lib/hook-limits.mjs';

const MICROS_PER_MS = 1000;
const BLOCK_STATUS = 2;

export const timedOut = (result) => result.error?.code === 'ETIMEDOUT';

export async function limitAnswer(scriptName, payload, limitMs, spent) {
  if (failsClosed(scriptName)) {
    const { timeoutRefusal } = await import('./hand-write-timeout.mjs');
    const refusal = timeoutRefusal(payload);
    if (refusal) return { status: BLOCK_STATUS, stderr: refusal };
  }
  const cpu = process.cpuUsage();
  const cpuMs = Math.round((cpu.user + cpu.system) / MICROS_PER_MS);
  return {
    status: 0,
    stderr: `compat-run: ${scriptName} passed its ${limitMs} ms limit and was ended; failing open (launcher cpu ${cpuMs} ms; boot ${spent.boot}, payload ${spent.payload}, hook ${spent.hook}, after ${spent.after} ms)\n`,
  };
}
