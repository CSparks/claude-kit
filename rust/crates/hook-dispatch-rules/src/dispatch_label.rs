//! What a delegation's call must carry so its row names its model (hooks/lib/dispatch-label.mjs).

use std::io;

use kit_base::jstext;
use kit_store::dispatch::dispatch_job::job_families;
use kit_store::tickets::model_tag::{model_display, tag_description};
use serde_json::Value;

use crate::context::Dispatch;
use crate::js::text;

pub const LABEL_CHECK: &str = "dispatch-label";

/// `(part, wants)`, as `q gates agent` prints them.
pub const LABEL_REQUIREMENTS: [(&str, &str); 2] = [
    ("model", "a dispatch with a job passes model:'<family>', the capability table's family for that job"),
    ("description", "the description starts with the model tag, exactly `[<Family N.M>] <text>` (for example `[Sonnet 5.5] Fix the gate`); a hand-written or missing tag is not accepted"),
];

#[derive(Clone, Debug, PartialEq)]
pub struct LabelProblem {
    pub part: &'static str,
    pub wanted: String,
}

pub fn label_block_text(problems: &[LabelProblem]) -> String {
    let mut lines = vec![format!("BLOCKED: this delegation is not in the canonical form ({LABEL_CHECK}, KIT-T897). Change every field below, then resend once:")];
    lines.extend(problems.iter().map(|x| format!("  - {}: {}", x.part, x.wanted)));
    lines.push("The hook never rewrites a call.".to_string());
    lines.push(String::new());
    lines.join("\n")
}

/// Empty when the call is in the canonical form. `payload` is the whole hook payload.
/// An error means the capability table cannot be read; the dispatch is then refused.
pub fn label_problems(call: &Dispatch, payload: &Value) -> io::Result<Vec<LabelProblem>> {
    let mut problems = Vec::new();
    let ladder = call.ladder()?;
    let job = if jstext::trim(text(call.input, "model")).is_empty() { call.job() } else { String::new() };
    let family = ladder.jobs.get(&job).and_then(Value::as_object).and_then(|row| job_families(row).into_iter().next()).unwrap_or_default();
    if !family.is_empty() {
        problems.push(LabelProblem { part: "model", wanted: format!("pass model:'{family}', the capability table's family for job {job}") });
    }
    let description = text(call.input, "description");
    if jstext::trim(description).is_empty() {
        return Ok(problems);
    }
    let raw = if family.is_empty() { call.definitions().resolve_dispatch_model(call.root, call.input, payload) } else { family };
    let display = model_display(&raw, Some(&ladder));
    if !display.is_empty() {
        let canonical = tag_description(description, &display, Some(&ladder));
        if canonical != description {
            problems.push(LabelProblem { part: "description", wanted: format!("resend description as {}", Value::from(canonical)) });
        }
    }
    Ok(problems)
}
