// gate-dry-run — the dry run of a gated call (`q gates reply --draft`, `q gates agent --draft`): each live gate script runs as
// its own process on a draft payload, so the dry run and the live hook decide through the same code and cannot drift apart.
// Nothing the gates remember or write outlives the run:
//   - the gate-dry-flag is set, so a filed ticket, a SESSION anchor note, a queued dispatch and a registered writer are skipped;
//   - the once-per-finding memory (block-once, turn state, heartbeats) lives in a throwaway directory, which also makes the run
//     judge the draft as a first sighting: stricter than the live hook after an earlier block, never laxer.
//
//   runDryGates(scripts, payload, { cwd, env }) -> Promise<[{ gate, code, out, err }]>  one entry per script, input order
//   gateVerdicts(results)                       -> { blocks: [{ gate, text }], notes: [{ gate, text }] }
//       a block is an exit 2 and its stderr; a note is the stderr (or advisory text) of a gate that let the call through

import { mkdirSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { GATE_DRY_RUN_ENV } from './gate-dry-flag.mjs';
import { runGate } from './question-gates-run.mjs';

const BLOCKED = 2;
const SANDBOX_PREFIX = 'kit-gate-dry-run-';

const TEMP_VARIABLES = ['TEMP', 'TMP', 'TMPDIR'];

// Windows names its variables without case: a base `Temp` beside the sandbox's `TEMP` would leave the child either one.
function sandboxEnv(base, sandbox) {
  const turnState = join(sandbox, 'turnstate');
  mkdirSync(turnState);
  const kept = Object.fromEntries(Object.entries(base).filter(([name]) => !TEMP_VARIABLES.includes(name.toUpperCase())));
  return { ...kept, [GATE_DRY_RUN_ENV]: '1', CLAUDE_KIT_TURN_STATE: turnState, ...Object.fromEntries(TEMP_VARIABLES.map((name) => [name, sandbox])) };
}

export async function runDryGates(scripts, payload, { cwd = process.cwd(), env = process.env, extraEnv = {} } = {}) {
  const sandbox = mkdtempSync(join(tmpdir(), SANDBOX_PREFIX));
  try {
    const input = JSON.stringify(payload);
    const gateEnv = { ...sandboxEnv(env, sandbox), ...extraEnv };
    return await Promise.all(scripts.map(async (script) => ({ gate: script.replace(/\.mjs$/, ''), ...(await runGate(script, input, { cwd, env: gateEnv })) })));
  } finally {
    rmSync(sandbox, { recursive: true, force: true });
  }
}

const advisoryOf = (out) => {
  try { return JSON.parse(out)?.hookSpecificOutput?.additionalContext || ''; } catch { return ''; }
};

export function gateVerdicts(results) {
  const blocks = results.filter((r) => r.code === BLOCKED).map((r) => ({ gate: r.gate, text: (r.err || r.out).trim() }));
  const notes = results.filter((r) => r.code !== BLOCKED).map((r) => ({ gate: r.gate, text: [r.err.trim(), advisoryOf(r.out)].filter(Boolean).join('\n') })).filter((n) => n.text);
  return { blocks, notes };
}
