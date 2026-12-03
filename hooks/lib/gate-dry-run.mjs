// gate-dry-run — the dry run of a gated call (`q gates reply --draft`, `q gates agent --draft`): each live gate script runs as
// its own process on a draft payload, so the dry run and the live hook decide through the same code and cannot drift apart.
// The gate-dry-flag is set for those processes: they read everything the live hook reads (its once-per-finding memory, turn
// state, holder ledgers) and write none of it, and a filed ticket, a SESSION anchor note, a queued dispatch and a registered
// writer are skipped. A live call after a dry run is judged exactly as if the dry run had not happened.
//
//   runDryGates(scripts, payload, { cwd, env, extraEnv }) -> Promise<[{ gate, code, out, err }]>  one entry per script, input order
//   gateVerdicts(results)                                 -> { blocks: [{ gate, text }], notes: [{ gate, text }] }
//       a block is an exit 2 and its stderr; a note is the stderr (or advisory text) of a gate that let the call through

import { GATE_DRY_RUN_ENV } from './gate-dry-flag.mjs';
import { runGate } from './question-gates-run.mjs';

const BLOCKED = 2;

export async function runDryGates(scripts, payload, { cwd = process.cwd(), env = process.env, extraEnv = {} } = {}) {
  const input = JSON.stringify(payload);
  const gateEnv = { ...env, [GATE_DRY_RUN_ENV]: '1', ...extraEnv };
  return Promise.all(scripts.map(async (script) => ({ gate: script.replace(/\.mjs$/, ''), ...(await runGate(script, input, { cwd, env: gateEnv })) })));
}

const advisoryOf = (out) => {
  try { return JSON.parse(out)?.hookSpecificOutput?.additionalContext || ''; } catch { return ''; }
};

export function gateVerdicts(results) {
  const blocks = results.filter((r) => r.code === BLOCKED).map((r) => ({ gate: r.gate, text: (r.err || r.out).trim() }));
  const notes = results.filter((r) => r.code !== BLOCKED).map((r) => ({ gate: r.gate, text: [r.err.trim(), advisoryOf(r.out)].filter(Boolean).join('\n') })).filter((n) => n.text);
  return { blocks, notes };
}
