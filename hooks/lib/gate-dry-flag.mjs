// gate-dry-flag — the one switch of a gate dry run (`q gates reply|agent --draft`, lib/gate-dry-run.mjs). A gate script run
// with the flag set decides exactly as it does live, and every write that outlives the call is skipped: a filed ticket, a
// note in the SESSION anchor, a queued dispatch, a registered writer. Each such writer asks isGateDryRun() before it writes.
//
//   GATE_DRY_RUN_ENV   the environment variable the dry run sets for the gate processes it starts
//   isGateDryRun(env)  -> true when the flag is set in `env` (the process environment by default)

export const GATE_DRY_RUN_ENV = 'CLAUDE_KIT_GATE_DRY_RUN';

export const isGateDryRun = (env = process.env) => env[GATE_DRY_RUN_ENV] === '1';
