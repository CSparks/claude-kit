//! Job-typed dispatch (hooks/dispatch-job.mjs): every delegation names the job it serves, and the capability table says
//! which family runs it.

use std::io;

use kit_base::jstext;
use serde_json::Value;

use super::dispatch_outcomes::family_of;
use super::gate_jobs::{read_ladder, RESOLVE_COMMAND};
use super::{js_string, string_or_empty, Row};
use crate::difficulty::assessed_family;
use crate::frameworks::agent_outcome::declared_job;
use crate::tickets::gate_tokens::MODEL_OVERRIDE;
use crate::tickets::model_tag::Definitions;

pub const JOB_CHECK: &str = "dispatch-job";
const CLAUDE_FAMILIES: [&str; 4] = ["fable", "opus", "sonnet", "haiku"];

fn text<'a>(input: &'a Value, key: &str) -> &'a str {
    input.get(key).and_then(Value::as_str).unwrap_or("")
}

fn agent_type(input: &Value) -> String {
    let kind = string_or_empty(input.get("subagent_type"));
    if kind.is_empty() {
        string_or_empty(input.get("agent_type"))
    } else {
        kind
    }
}

/// The job id from `[job: x]` in the prompt, message or description, else the agent definition's default, else empty.
pub fn dispatch_job(definitions: &Definitions, root: &str, input: &Value) -> String {
    ["prompt", "message", "description"]
        .iter()
        .map(|key| declared_job(text(input, key)))
        .find(|job| !job.is_empty())
        .unwrap_or_else(|| definitions.definition_job(root, &agent_type(input)))
}

/// The reason in `[model-override: <reason>]`, or empty.
pub fn model_override(prompt: &str) -> String {
    let found = MODEL_OVERRIDE.regex().and_then(|p| p.captures(prompt));
    found.and_then(|c| c.get(1)).map_or_else(String::new, |reason| jstext::trim(reason.as_str()).to_string())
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
    pub definitions: &'a Definitions<'a>,
    pub root: &'a str,
    pub input: &'a Value,
    pub prompt: &'a str,
    pub footer: &'a str,
}

/// The `dispatch-job` block for a dispatch with no job, an unknown job or a model outside the job's families. An error
/// when the capability table cannot be read.
pub fn job_block(query: &JobQuery) -> io::Result<Option<String>> {
    let jobs = read_ladder(query.definitions)?.jobs;
    let agent = Some(agent_type(query.input)).filter(|a| !a.is_empty()).unwrap_or_else(|| "(default)".to_string());
    let job = dispatch_job(query.definitions, query.root, query.input);
    let Some(row) = jobs.get(&job).and_then(Value::as_object) else {
        let named = if job.is_empty() { "no job".to_string() } else { format!("unknown job \"{job}\"") };
        let ids: Vec<&str> = jobs.keys().map(String::as_str).collect();
        return Ok(Some(
            [
                format!("BLOCKED: this delegation names {named} (KIT-T419)."),
                format!("  agent: {agent}"),
                String::new(),
                "The capability table routes by job type; a dispatch with no job is free-hand routing.".to_string(),
                format!("Job ids: {}.", ids.join(", ")),
                "Fix: add [job: <id>] to the prompt or description (an agent definition may carry a default job:).".to_string(),
                format!("Resolve the family: {RESOLVE_COMMAND} --job <id>"),
                String::new(),
                query.footer.to_string(),
            ]
            .join("\n"),
        ));
    };
    let model = jstext::trim(text(query.input, "model"));
    if model.is_empty() {
        return Ok(None);
    }
    let allowed = job_families(row);
    let family = family_of(model);
    // A difficulty assessment decides the family (KIT-D170); the dispatch-difficulty check judges the model against it.
    if allowed.contains(&family) || !model_override(query.prompt).is_empty() || assessed_family(query.prompt) == family {
        return Ok(None);
    }
    let shown = |key: &str| row.get(key).map(js_string).unwrap_or_else(|| "undefined".to_string());
    let close = if allowed.len() > 1 { ")" } else { "" };
    Ok(Some(
        [
            format!("BLOCKED: model \"{model}\" differs from the capability table for job \"{job}\" (KIT-T419)."),
            format!("  agent: {agent}   table row: {job} -> {}{close}  evidence {}  ({})", allowed.join(" (fallback "), shown("evidence"), shown("source")),
            String::new(),
            "Fix: dispatch the table family, or omit model and let the job decide.".to_string(),
            "A deliberate exception: add [model-override: <reason>] to the prompt; the reason is logged on the roster row.".to_string(),
            String::new(),
            query.footer.to_string(),
        ]
        .join("\n"),
    ))
}
