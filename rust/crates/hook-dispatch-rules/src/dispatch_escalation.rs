//! The `dispatch-escalation` check of the dispatch gate (hooks/dispatch-escalation.mjs): a job no dearer than the
//! default of the ticket type the brief names, unless tagged.

use std::io;
use std::path::Path;

use kit_base::jspath::{self, Style};
use kit_base::jstext;
use kit_store::difficulty::assessed_family;
use kit_store::dispatch::dispatch_outcomes::family_of;
use kit_store::tickets::dispatch_ladder::Ladder;
use kit_store::tickets::gate_tokens::ESCALATE;
use serde_json::Value;

use crate::context::Dispatch;
use crate::js::{re, text, unique};

pub const ESCALATION_CHECK: &str = "dispatch-escalation";
const REGRESSION_ONLY_JOB: &str = "forensic";
const NO_TICKET_READ_ONLY_JOB: &str = "research";

pub fn escalate_reason(prompt: &str) -> String {
    let found = ESCALATE.regex().and_then(|r| r.captures(prompt));
    found.map_or_else(String::new, |c| jstext::trim(&c[1]).to_string())
}

fn ticket_type(roots: &[String], id: &str) -> Option<String> {
    for root in roots {
        for dir in [jspath::join(Style::native(), &[root, ".ai", "tickets"]), jspath::join(Style::native(), &[root, ".ai", "tickets", "archive"])] {
            let Ok(entries) = std::fs::read_dir(&dir) else { continue };
            let prefix = format!("{id}-");
            let whole = format!("{id}.md");
            let mut files: Vec<String> = entries.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|f| f.starts_with(&prefix) || *f == whole).collect();
            files.sort_by(|a, b| jstext::cmp_utf16(a, b));
            let Some(file) = files.first() else { continue };
            let bytes = std::fs::read(jspath::join(Style::native(), &[&dir, file])).unwrap_or_default();
            let body = String::from_utf8_lossy(&bytes);
            let head = re!(r"(?m)^---\s*$").split(&body).nth(1).unwrap_or("");
            return Some(re!(r"(?m)^type:[ \t]*([\w-]+)").captures(head).map_or_else(|| "*".to_string(), |c| c[1].to_string()));
        }
    }
    None
}

/// A checkout's own store plus each submodule's.
fn store_roots(roots: &[String]) -> Vec<String> {
    let mut all = Vec::new();
    for root in roots {
        all.push(root.clone());
        let Ok(bytes) = std::fs::read(Path::new(root).join(".gitmodules")) else { continue };
        // The JavaScript pattern reads `s` where it means a space; it is matched as written.
        for m in re!(r"(?m)^s*paths*=s*([^\n\r]+?)s*$").captures_iter(&String::from_utf8_lossy(&bytes)) {
            all.push(jspath::join(Style::native(), &[root, &m[1]]));
        }
    }
    all
}

/// The types of every ticket id the text names; an id found nowhere counts as `*` when others were typed.
pub fn ticket_types(roots: &[String], text: &str) -> Vec<String> {
    let stores = store_roots(roots);
    let mut types = Vec::new();
    let mut untyped = 0;
    for id in unique(re!(r"\b[A-Z][A-Z0-9]*-T\d{1,4}\b").find_iter(text).map(|m| m.as_str().to_string())) {
        match ticket_type(&stores, &id) {
            Some(kind) => types.push(kind),
            None => untyped += 1,
        }
    }
    if !types.is_empty() && untyped > 0 {
        types.push("*".to_string());
    }
    types
}

fn family_rank(family: &str) -> i32 {
    ["haiku", "sonnet", "opus", "fable"].iter().position(|f| *f == family).map_or(-1, |at| at as i32)
}

fn job_family<'a>(ladder: &'a Ladder, job: &str) -> &'a str {
    ladder.jobs.get(job).and_then(|row| row.get("family")).and_then(Value::as_str).unwrap_or("")
}

#[derive(Clone, Debug, PartialEq)]
pub struct Expected {
    pub job: String,
    pub why: String,
}

/// The cheapest defensible job to hold the dispatch to.
pub fn expected_job(ladder: &Ladder, types: &[String], read_only: bool) -> Option<Expected> {
    if types.is_empty() {
        return (read_only && ladder.jobs.contains_key(NO_TICKET_READ_ONLY_JOB))
            .then(|| Expected { job: NO_TICKET_READ_ONLY_JOB.to_string(), why: "read-only diagnosis with no ticket named".to_string() });
    }
    let mut best: Option<Expected> = None;
    for kind in types {
        let job = [kind.as_str(), "*"].iter().find_map(|k| ladder.default_job.get(*k).and_then(Value::as_str).filter(|j| !j.is_empty()));
        let Some(job) = job else { continue };
        let dearer = best.as_ref().is_none_or(|b| family_rank(job_family(ladder, job)) > family_rank(job_family(ladder, &b.job)));
        if dearer {
            best = Some(Expected { job: job.to_string(), why: format!("ticket type \"{kind}\"") });
        }
    }
    best
}

/// An error means the capability table cannot be read; the dispatch is then refused.
pub fn escalation_block(call: &Dispatch, read_only: bool, footer: &str) -> io::Result<Option<String>> {
    let job = call.job();
    let ladder = call.ladder()?;
    let Some(row) = ladder.jobs.get(&job) else { return Ok(None) };
    // A well-formed assessment justifies its family; dispatch-difficulty judges the model.
    if row.get("self_escalating") == Some(&Value::Bool(true)) || !escalate_reason(call.prompt).is_empty() || !assessed_family(call.prompt).is_empty() {
        return Ok(None);
    }
    let brief = format!("{}\n{}", call.prompt, call.description());
    let target = call.target_root();
    let roots = if target == call.root { vec![call.root.to_string()] } else { vec![target, call.root.to_string()] };
    let types = ticket_types(&roots, &brief);
    let Some(expected) = expected_job(&ladder, &types, read_only) else { return Ok(None) };

    let model = jstext::trim(text(call.input, "model"));
    let model_family = if model.is_empty() { String::new() } else { family_of(model) };
    let limit = family_rank(job_family(&ladder, &expected.job));
    let outranks = family_rank(job_family(&ladder, &job)).max(family_rank(&model_family)) > limit;
    let needs_regression = job == REGRESSION_ONLY_JOB && !types.iter().any(|t| t == "regression");
    if !outranks && !needs_regression {
        return Ok(None);
    }
    let cheaper = job_family(&ladder, &expected.job);
    let spent = if model.is_empty() { job_family(&ladder, &job) } else { &model_family };
    let reason = if needs_regression && !outranks {
        format!("job \"{job}\" is the regression first pass, and no regression ticket is named")
    } else {
        format!("job \"{job}\" ({spent}) outranks \"{}\" ({cheaper}), the default for {}", expected.job, expected.why)
    };
    Ok(Some(
        [
            format!("BLOCKED: dispatch escalates past the default job (KIT-T432). {reason}."),
            format!("  agent: {}   table: .ai/config.yml dispatch.default_job", call.agent_label()),
            String::new(),
            "Sonnet 5.5 handles straightforward fixes, diagnosis and wiring. Opus design/forensic writes the plan and apply brief".to_string(),
            "(file:line, exact change, test, acceptance); sonnet applies it. An opus build is the exception.".to_string(),
            format!("Fix: dispatch [job: {}] ({cheaper}).", expected.job),
            "A deliberate escalation: add [escalate: <reason>] to the prompt (a failed first pass, spatial work, a regression).".to_string(),
            String::new(),
            footer.to_string(),
        ]
        .join("\n"),
    ))
}
