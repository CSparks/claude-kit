//! `builds --result` on a run that has not ended: an agent asks once, then hands off (KIT-T2393). A run that has
//! ended always answers.

use std::sync::LazyLock;

use hook_core::Call;
use kit_broker::builds::detached_run::locate_run;
use kit_shell::shell_cwd::command_cwd;
use kit_shell::shell_segments::shell_of_tool;
use regex::Regex;
use serde_json::Value;

use crate::pattern;

const RUNNING: &str = "running";

static RESULT_ASK: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?:^|[\s;&|(])builds(?:\.cmd|\.mjs)?\s+--result\s+(run-[0-9A-Za-z_-]+)"));

/// The run the call asks about, while its record says it is running.
pub fn open_run(call: &Call) -> Option<String> {
    let command = call.payload.command();
    let id = RESULT_ASK.captures(command)?[1].to_string();
    let env = &call.env;
    let cwd = command_cwd(command, &call.cwd, None, shell_of_tool(call.payload.tool_name()), env);
    let (record, _) = locate_run(&cwd, &id, env);
    record.filter(|record| record["status"] == RUNNING).map(|_| id)
}

/// Counts the ask in `state`; the refusal from the second one on.
pub fn ask(state: &mut Value, run: &str) -> Option<String> {
    let count = state["asks"][run].as_i64().unwrap_or(0) + 1;
    state["asks"][run] = count.into();
    (count > 1).then(|| format!("BLOCKED: {run} has not ended. Write your handoff naming it and end; the orchestrator resumes you when the run ends."))
}
