//! The switch of a gate dry run: with it set, a check decides as it does live and skips every lasting write.

use crate::env::Env;

pub const GATE_DRY_RUN_ENV: &str = "CLAUDE_KIT_GATE_DRY_RUN";

pub fn is_gate_dry_run(env: &Env) -> bool {
    env.get(GATE_DRY_RUN_ENV) == Some("1")
}
