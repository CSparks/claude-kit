//! The capability table as `q gates agent` prints it (hooks/lib/gate-jobs.mjs).

pub const RESOLVE_COMMAND: &str = "node \"$HOME/.claude/claude-kit-runtime/current/scripts/dispatch-ladder.mjs\" resolve";

/// The capability table's job ids, in table order.
pub fn job_ids(kit_root: &str) -> Vec<String> {
    todo!()
}

/// Printable lines: the jobs, then each agent type's default job; `root` adds its `.claude/agents`.
pub fn jobs_section(kit_root: &str, root: Option<&str>) -> Vec<String> {
    todo!()
}
