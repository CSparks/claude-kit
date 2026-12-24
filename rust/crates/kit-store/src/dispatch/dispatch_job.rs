//! Job-typed dispatch (hooks/dispatch-job.mjs): every delegation names the job it serves, and the capability table says
//! which family runs it.

use serde_json::Value;

use super::Row;

pub const JOB_CHECK: &str = "dispatch-job";
const CLAUDE_FAMILIES: [&str; 4] = ["fable", "opus", "sonnet", "haiku"];

/// The job id from `[job: x]` in the prompt, message or description, else the agent definition's default, else empty.
pub fn dispatch_job(root: &str, input: &Value) -> String {
    todo!()
}

/// The reason in `[model-override: <reason>]`, or empty.
pub fn model_override(prompt: &str) -> String {
    todo!()
}

/// The Claude families a job row allows: its family, then its fallback.
pub fn job_families(row: &Row) -> Vec<String> {
    ["family", "fallback"]
        .iter()
        .filter_map(|key| row.get(*key).and_then(Value::as_str))
        .filter(|f| CLAUDE_FAMILIES.contains(f))
        .map(str::to_string)
        .collect()
}

pub struct JobQuery<'a> {
    pub kit_root: &'a str,
    pub root: &'a str,
    pub input: &'a Value,
    pub prompt: &'a str,
    pub footer: &'a str,
}

/// The `dispatch-job` block for a dispatch with no job, an unknown job or a model outside the job's families.
pub fn job_block(query: &JobQuery) -> Option<String> {
    todo!()
}
