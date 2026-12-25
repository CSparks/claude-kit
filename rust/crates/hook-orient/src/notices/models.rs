//! The model lines (scripts/dispatch-ladder.mjs, model-lineup.mjs, coordination-model.mjs, dispatch-report.mjs): a
//! project's own dispatch block, the capability table's age, the main thread's model and the open proposals to
//! change the table.

use std::collections::HashSet;

use hook_core::Call;
use hook_dispatch_rules::model_lineup::{capability_status, models_line};
use kit_base::jspath::{self, Style};
use kit_store::tickets::dispatch_ladder::{dispatch_drift, ladder_root, read_ladder, Ladder};
use kit_store::tickets::kit_bugs::kit_store_root;
use serde_json::Value;

use crate::budget::starts_block;

const FAMILIES: [&str; 4] = ["fable", "opus", "sonnet", "haiku"];
const RANKED: [&str; 5] = ["local-qwen", "haiku", "sonnet", "opus", "fable"];
const OUTCOMES_REL: &str = ".ai/dispatch-outcomes.jsonl";
const MIN_LANDINGS: u32 = 3;
const FLAG_RUNS: u32 = 2;
const PROPOSALS_SHOWN: usize = 3;
const DATE_CHARS: usize = 10;

fn text<'a>(row: &'a Value, key: &str) -> &'a str {
    row.get(key).and_then(Value::as_str).unwrap_or("")
}

/// The warning when the main thread runs another family than the table's coordination row names.
fn main_thread(model: &str, ladder: &Ladder) -> Option<String> {
    let lower = model.to_lowercase();
    let family = FAMILIES.iter().find(|f| lower.contains(*f))?;
    let row = text(ladder.jobs.get("coordination")?, "family");
    if row == *family {
        return None;
    }
    let plan = ladder.jobs.get("plan");
    let planners: Vec<&str> = ["family", "fallback"].iter().filter_map(|k| plan.map(|p| text(p, k))).filter(|f| !f.is_empty()).collect();
    let planners = if planners.is_empty() { "opus".to_string() } else { planners.join(", fallback ") };
    Some(format!(
        "!! main thread runs {family} ({model}); coordination runs on {row} (KIT-D098): switch with `/model {row}`. Planning is a dispatch to the plan job ({planners}), never this thread's work."
    ))
}

/// The dearness of a family, when the table ranks it.
fn rank(family: &str) -> Option<usize> {
    RANKED.iter().position(|known| *known == family)
}

/// The open proposals of one job's outcomes newer than its evidence date, in the order the models first appear.
fn proposals_of(job: &str, row: &Value, outcomes: &[Value]) -> Vec<String> {
    let row_family = text(row, "family");
    let Some(row_rank) = rank(row_family) else { return Vec::new() };
    if row.get("explicit_only").is_some_and(|v| v == &Value::Bool(true) || v.as_str().is_some_and(|s| !s.is_empty())) {
        return Vec::new();
    }
    let evidence = text(row, "evidence");
    let mut models: Vec<(&str, u32, u32)> = Vec::new();
    for outcome in outcomes.iter().filter(|o| text(o, "job") == job) {
        let date: String = text(outcome, "ts").chars().take(DATE_CHARS).collect();
        if !evidence.is_empty() && date.as_str() <= evidence {
            continue;
        }
        let model = match text(outcome, "model") {
            "" => "unknown",
            model => model,
        };
        let at = models.iter().position(|m| m.0 == model).unwrap_or_else(|| {
            models.push((model, 0, 0));
            models.len() - 1
        });
        if text(outcome, "outcome") == "failed" {
            models[at].2 += 1;
        } else {
            models[at].1 += 1;
        }
    }
    let mut out = Vec::new();
    for (model, landings, failures) in models {
        let Some(at) = rank(model) else { continue };
        if at < row_rank && at >= 1 && landings >= MIN_LANDINGS && failures == 0 {
            out.push(format!("{job}: {row_family}->{model} ({landings} landed clean)"));
        } else if at > row_rank && landings + failures >= FLAG_RUNS {
            out.push(format!("{job}: {model} on {row_family} row x{}", landings + failures));
        }
    }
    out
}

/// The `!! dispatch:` line over the outcome ledgers of these projects.
fn dispatch_line(call: &Call, roots: &[String], ladder: &Ladder) -> Option<String> {
    let mut seen = HashSet::new();
    let mut outcomes: Vec<Value> = Vec::new();
    for root in roots {
        let root = jspath::resolve(Style::native(), &call.cwd, &[root]);
        if !seen.insert(root.clone()) {
            continue;
        }
        let file = jspath::join(Style::native(), &[&root, OUTCOMES_REL]);
        let Some(ledger) = call.file_text(&file) else { continue };
        outcomes.extend(ledger.split('\n').filter(|l| !l.trim().is_empty()).filter_map(|l| serde_json::from_str::<Value>(l).ok()));
    }
    if outcomes.is_empty() {
        return None;
    }
    let open: Vec<String> = ladder.jobs.iter().flat_map(|(job, row)| proposals_of(job, row, &outcomes)).collect();
    if open.is_empty() {
        return None;
    }
    let shown = open.iter().take(PROPOSALS_SHOWN).map(String::as_str).collect::<Vec<_>>().join("; ");
    let more = if open.len() > PROPOSALS_SHOWN { "; ..." } else { "" };
    Some(format!("!! dispatch: {} open proposal(s) — {shown}{more} — node scripts/dispatch-report.mjs", open.len()))
}

pub fn lines(call: &Call, root: &str) -> Vec<String> {
    let mut out = Vec::new();
    let (env, kit_root) = (&call.env, &call.kit_root);
    if let Some(drift) = dispatch_drift(root, kit_root, &call.cwd) {
        out.push(format!("!! {drift}"));
    }
    // A table that cannot be read ends the group, as the one `try` around it does.
    let Ok(status) = capability_status(env, kit_root, call.clock.now_ms) else { return out };
    let line = models_line(&status, env, kit_root);
    out.push(if starts_block(&line) { line } else { format!("--- {line}") });
    let Ok(ladder) = read_ladder(kit_root, ladder_root(env, kit_root), env) else { return out };
    if !call.excluded("coordination-model", root) {
        out.extend(main_thread(call.payload.text("model"), &ladder));
    }
    let mut roots = vec![root.to_string()];
    roots.extend(kit_store_root(env));
    out.extend(dispatch_line(call, &roots, &ladder));
    out
}
