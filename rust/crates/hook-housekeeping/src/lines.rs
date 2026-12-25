//! The reminders that are about the machine and the kit: the review ages, the weekly reassessments, the installed
//! copy's drift and the doc review.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use hook_core::Call;
use hook_dispatch_rules::model_lineup::{capability_status, read_lineup};
use kit_background_facts::Run;
use kit_base::iso_time::date_parse;
use kit_base::jspath;
use kit_base::tree_walk::{is_source, walk_tree};
use kit_base::Env;
use kit_store::questions::bill_of_work::AWAITING_BILL;
use kit_store::tickets::frontmatter::{field, split_frontmatter};
use serde_json::Value;

use crate::REVIEW_DAYS;

const MISSING_AGE: i64 = 999;
const MS_PER_DAY: i64 = 86_400_000;
const DRIFT_LIST_MAX: usize = 4;
const INSTALL_KEY: &str = "claude-kit@claude-kit";
const SUBAGENT_MODEL_ENV: &str = "CLAUDE_CODE_SUBAGENT_MODEL";

fn home(env: &Env) -> PathBuf {
    PathBuf::from(env.home_dir())
}

fn days_since(now_ms: i64, file: &Path) -> Option<i64> {
    let changed = fs::metadata(file).ok()?.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    Some((now_ms - changed.as_millis() as i64).div_euclid(MS_PER_DAY))
}

fn memory_stamp(call: &Call) -> PathBuf {
    let encoded = call.env.home_dir().replace([':', '\\', '/', ' '], "-");
    home(&call.env).join(".claude").join("projects").join(encoded).join("memory").join(".last-reviewed")
}

pub(crate) fn maintenance_stamp(call: &Call) -> PathBuf {
    home(&call.env).join(".claude").join(".maintenance-last-reviewed")
}

/// Days since the memory and the maintenance review. Codex has no memory review.
pub(crate) fn review_ages(call: &Call) -> (i64, i64) {
    let age = |file: &Path| days_since(call.clock.now_ms, file).unwrap_or(MISSING_AGE);
    let memory = if call.env.non_empty("PLUGIN_ROOT").is_some() { 0 } else { age(&memory_stamp(call)) };
    (memory, age(&maintenance_stamp(call)))
}

pub(crate) fn memory_due(call: &Call, age: i64) -> String {
    format!(
        "MEMORY REVIEW DUE ({age}d since last review). Before ending this session, present the current MEMORY.md index and ask the user what to prune, merge, or keep. After review, touch {}.",
        memory_stamp(call).display()
    )
}

/// A due review is an open notice: the agent is dispatched only inside a signed bill of work.
fn directive(title: &str, age: Option<i64>, job: &str, brief: &str, receipt: &str) -> String {
    let since = age.map_or_else(|| "never run".to_string(), |age| format!("{age}d since the last run"));
    format!("{title} DUE ({since}) — OPEN, {AWAITING_BILL}: raise it to the maintainer; dispatch nothing until he signs it. If signed: an agent (sonnet, [job: {job}]). Brief: {brief} The agent applies the safe part itself and raises only exceptions, one line each. Receipt: \"{receipt}\".")
}

fn age_of(now_ms: i64, date: &str) -> Option<i64> {
    date_parse(date, 0).map(|at| (now_ms - at).div_euclid(MS_PER_DAY))
}

/// The reminder of the kit in `run.repo`, empty while none is due.
pub(crate) fn model_reassessment(run: &Run) -> Option<String> {
    let kit_root = &run.repo;
    let lineup = read_lineup(&run.env, kit_root);
    let refreshed = lineup.as_ref().and_then(|l| l.get("refreshed")).and_then(Value::as_str).unwrap_or("");
    let status = match capability_status(&run.env, kit_root, run.now_ms) {
        Ok(status) => status,
        Err(error) => return Some(format!("WEEKLY MODEL REASSESSMENT: not checked, the capability table cannot be read: {error}")),
    };
    // Either date missing means never refreshed.
    let age = age_of(run.now_ms, refreshed).zip(status.age_days).map(|(a, b)| a.max(b));
    let period = status.refresh_days as i64;
    if age.is_some_and(|age| age < period - 1) {
        return Some(String::new());
    }
    let brief = format!(
        "in {kit_root}: web-research what each current model can do for EVERY dispatch.jobs row (benchmarks plus named hands-on reports, each source graded A Anthropic / B named hands-on / C aggregator) and write research/models-capability-<date>.md with a table whose columns include Job and Basis, one row per job; then run node scripts/model-refresh.mjs (it refuses without that table); re-date only the rows the evidence confirms with node scripts/job-capability.mjs redate <date> <job,job|all>; commit and push. Rank by cost per landing: routing decides how fast the weekly usage limit is hit."
    );
    let left = age.map(|age| period - age);
    let when = match left {
        Some(days) if days >= 0 => format!("in {} day{}", days + 1, if days > 0 { "s" } else { "" }),
        _ => "now".to_string(),
    };
    Some(format!(
        "{} Exceptions: a proposed family change on a row; a model or alias you cannot resolve. Every agent dispatch is refused {when} until this reassessment lands (the dispatch check prints its tags and steps): raise it for signing first.",
        directive("WEEKLY MODEL REASSESSMENT", age, "research", &brief, "model reassessment <date>: N rows confirmed, M exceptions")
    ))
}

pub(crate) fn context_review(call: &Call) -> Option<String> {
    let stamp = call.env.non_empty("CLAUDE_KIT_BUDGET_STAMP").map_or_else(|| home(&call.env).join(".claude").join("context-budget.json"), PathBuf::from);
    let record: Option<Value> = fs::read_to_string(stamp).ok().and_then(|text| serde_json::from_str(&text).ok());
    let age = record.as_ref().and_then(|r| r.get("reviewed")?.as_str()).and_then(|date| age_of(call.clock.now_ms, date));
    if age.is_some_and(|age| age < REVIEW_DAYS) {
        return None;
    }
    let brief = format!("in {}: run node scripts/context-budget.mjs --record; for each oversize item file a ticket (cap) naming the docs/ home it moves to; apply the safe trims yourself (SESSION.md back to one screen, orient sections cut). Ceremonial context is pointers and hard rules only; the ceiling is 25k tokens.", call.kit_root);
    Some(format!("{} Exception: an injection that cannot get under 25k.", directive("WEEKLY CONTEXT-BUDGET REVIEW", age, "wiring", &brief, "context budget <date>: N projects, largest X tokens, M exceptions")))
}

pub(crate) fn subagent_model(call: &Call) -> Option<String> {
    let value = call.env.non_empty(SUBAGENT_MODEL_ENV)?;
    Some(format!("SUBAGENT MODEL OVERRIDE: {SUBAGENT_MODEL_ENV}={value} is set in this environment — it overrides the Agent-tool model param AND every agent frontmatter pin, flattening the dispatch ladder. Unset it unless deliberate."))
}

/// The model and effort each agent file of a folder pins, by file name.
fn pins(folder: &Path) -> Vec<(String, String, String)> {
    let Ok(entries) = fs::read_dir(folder) else { return Vec::new() };
    let mut names: Vec<String> = entries.flatten().filter_map(|e| e.file_name().into_string().ok()).filter(|n| n.ends_with(".md") && n != "README.md").collect();
    names.sort();
    names
        .into_iter()
        .map(|name| {
            let text = fs::read_to_string(folder.join(&name)).unwrap_or_default();
            let front = split_frontmatter(&text).map_or("", |split| split.fm);
            let (model, effort) = (field(front, "model"), field(front, "effort"));
            (name, model, effort)
        })
        .collect()
}

/// The installed plugin's agent pins against the source's, in the kit's own repo.
pub(crate) fn agent_drift(call: &Call, root: &str) -> Option<String> {
    let source = Path::new(root).join("agents");
    let manifest = fs::read_to_string(Path::new(root).join(".claude-plugin").join("plugin.json")).ok()?;
    if serde_json::from_str::<Value>(&manifest).ok()?.get("name")? != "claude-kit" || !source.exists() {
        return None;
    }
    let plugins = home(&call.env).join(".claude").join("plugins");
    let registry: Option<Value> = fs::read_to_string(plugins.join("installed_plugins.json")).ok().and_then(|t| serde_json::from_str(&t).ok());
    let named = registry.and_then(|r| Some(PathBuf::from(r.get("plugins")?.get(INSTALL_KEY)?.get(0)?.get("installPath")?.as_str()?)));
    let install = named.into_iter().chain([plugins.join("marketplaces").join("claude-kit")]).find(|p| p.join("agents").exists())?;
    if fs::symlink_metadata(&install).is_ok_and(|m| m.file_type().is_symlink()) {
        return None;
    }
    let installed = pins(&install.join("agents"));
    let or_none = |value: &str| if value.is_empty() { "none".to_string() } else { value.to_string() };
    let mut problems = Vec::new();
    for (file, model, effort) in pins(&source) {
        let Some((_, got_model, got_effort)) = installed.iter().find(|(name, ..)| *name == file) else {
            problems.push(format!("{file}: missing from the installed copy"));
            continue;
        };
        if *got_model != model {
            problems.push(format!("{file}: installed model `{}` != source `{}`", or_none(got_model), or_none(&model)));
        }
        if *got_effort != effort {
            problems.push(format!("{file}: installed effort `{}` != source `{effort}`", or_none(got_effort)));
        }
    }
    if problems.is_empty() {
        return None;
    }
    let shown = problems[..problems.len().min(DRIFT_LIST_MAX)].join("; ");
    let more = if problems.len() > DRIFT_LIST_MAX { format!(" (+{} more)", problems.len() - DRIFT_LIST_MAX) } else { String::new() };
    Some(format!("AGENT PIN DRIFT: the installed claude-kit copy disagrees with source — {shown}{more}. Dispatches on those agent types inherit the session model. Resync: node <kit>/scripts/dev-link.mjs (or /plugin update claude-kit)."))
}

/// One stamp per physical root under `~/.claude/.doc-review/`; due when missing or a week old and there is source.
pub(crate) fn doc_review(run: &Run) -> Option<String> {
    let root = &run.repo;
    let real = jspath::realpath(root).unwrap_or_else(|| root.to_string());
    let real = if run.env.is_windows() { real.to_lowercase() } else { real };
    let key = real.replace([':', '/', ' '], "-");
    let key = Some(key.trim_start_matches('-')).filter(|k| !k.is_empty()).unwrap_or("root");
    let age = days_since(run.now_ms, &home(&run.env).join(".claude").join(".doc-review").join(key));
    if age.is_some_and(|age| age < REVIEW_DAYS) || !walk_tree(root, "").iter().any(|(_, entry)| entry.files.iter().any(|f| is_source(f))) {
        return Some(String::new());
    }
    let since = age.map_or_else(|| "never reviewed".to_string(), |age| format!("{age}d since last review"));
    Some(format!("DOC + STRUCTURE REVIEW DUE ({since}). Run node <kit>/scripts/doc-review.mjs, present the grouped findings, ask what to act on; then node <kit>/scripts/doc-review.mjs --done."))
}
