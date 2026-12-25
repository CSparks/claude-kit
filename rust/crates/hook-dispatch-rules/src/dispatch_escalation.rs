//! The `dispatch-escalation` check of the dispatch gate (hooks/dispatch-escalation.mjs): a job no dearer than the
//! default of the ticket type the brief names, unless tagged.

use std::io;
use std::path::Path;

use kit_base::jspath::{self, Style};
use kit_base::{jstext, Env};
use kit_store::cache::{project_items, Query, Unavailable};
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

/// The types of every ticket id the text names, as the database holds them; an id found nowhere counts as `*` when
/// others were typed. The first store that holds an id answers for it.
pub fn ticket_types(env: &Env, roots: &[String], text: &str) -> Result<Vec<String>, Unavailable> {
    let ids = unique(re!(r"\b[A-Z][A-Z0-9]*-T\d{1,4}\b").find_iter(text).map(|m| m.as_str().to_string()));
    let mut found: Vec<Option<String>> = vec![None; ids.len()];
    for root in store_roots(roots) {
        if found.iter().all(Option::is_some) || !Path::new(&root).join(".ai").join("tickets").exists() {
            continue;
        }
        let wanted: Vec<&str> = ids.iter().map(String::as_str).collect();
        let items = project_items(env, &root, Query { stores: &["tickets"], ids: &wanted, ..Query::default() })?;
        for (id, kind) in ids.iter().zip(found.iter_mut()) {
            if kind.is_none() {
                let item = items.iter().find(|(item, _)| item.id == *id);
                *kind = item.map(|(item, _)| if item.kind.is_empty() { "*".to_string() } else { item.kind.clone() });
            }
        }
    }
    let untyped = found.iter().any(Option::is_none);
    let mut types: Vec<String> = found.into_iter().flatten().collect();
    if !types.is_empty() && untyped {
        types.push("*".to_string());
    }
    Ok(types)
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

/// An outer error means the capability table cannot be read; the dispatch is then refused. An inner one means the
/// database could not name the ticket types; nothing was judged.
pub fn escalation_block(call: &Dispatch, read_only: bool, footer: &str) -> io::Result<Result<Option<String>, Unavailable>> {
    let job = call.job();
    let ladder = call.ladder()?;
    let Some(row) = ladder.jobs.get(&job) else { return Ok(Ok(None)) };
    // A well-formed assessment justifies its family; dispatch-difficulty judges the model.
    if row.get("self_escalating") == Some(&Value::Bool(true)) || !escalate_reason(call.prompt).is_empty() || !assessed_family(call.prompt).is_empty() {
        return Ok(Ok(None));
    }
    let brief = format!("{}\n{}", call.prompt, call.description());
    let target = call.target_root();
    let roots = if target == call.root { vec![call.root.to_string()] } else { vec![target, call.root.to_string()] };
    let types = match ticket_types(call.env, &roots, &brief) {
        Ok(types) => types,
        Err(why) => return Ok(Err(why)),
    };
    let Some(expected) = expected_job(&ladder, &types, read_only) else { return Ok(Ok(None)) };

    let model = jstext::trim(text(call.input, "model"));
    let model_family = if model.is_empty() { String::new() } else { family_of(model) };
    let limit = family_rank(job_family(&ladder, &expected.job));
    let outranks = family_rank(job_family(&ladder, &job)).max(family_rank(&model_family)) > limit;
    let needs_regression = job == REGRESSION_ONLY_JOB && !types.iter().any(|t| t == "regression");
    if !outranks && !needs_regression {
        return Ok(Ok(None));
    }
    let cheaper = job_family(&ladder, &expected.job);
    let spent = if model.is_empty() { job_family(&ladder, &job) } else { &model_family };
    let reason = if needs_regression && !outranks {
        format!("job \"{job}\" is the regression first pass, and no regression ticket is named")
    } else {
        format!("job \"{job}\" ({spent}) outranks \"{}\" ({cheaper}), the default for {}", expected.job, expected.why)
    };
    Ok(Ok(Some(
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
    )))
}
