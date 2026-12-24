//! The `patch-worker-discipline` check of the dispatch gate (hooks/dispatch-worker.mjs).

use kit_broker::config::BrokerConfig;
use kit_store::dispatch::dispatch_broker::declared_paths;
use kit_store::frameworks::path_overlap::overlaps;
use kit_store::tickets::agent_roster::Row;
use kit_store::tickets::gate_tokens::PATHS_UNKNOWN;
use serde_json::Value;

use crate::context::Dispatch;
use crate::js::{first, re};

pub const WORKER_CHECK: &str = "patch-worker-discipline";
pub const DEFAULT_WRITER_CAP: u32 = 3;
pub const TRAIN_RULES: [&str; 4] = [
    "Train rules for this worker (one build carries every disjoint queued patch):",
    "  - no hand --pin where auto_pin is on: the broker pins the consumer after a submodule landing;",
    "  - a Cargo.toml / Cargo.lock edit rides in the same job as the code that needs it;",
    "  - patches touch disjoint files; check-only first, then --land; the queue is not a compiler.",
];

/// The paths a brief declares (`[paths: *]` = `*`), or `None` when it declares none.
pub fn worker_paths(prompt: &str, tree: &str) -> Option<Vec<String>> {
    declared_paths(prompt, tree).or_else(|| PATHS_UNKNOWN.is_in(prompt).then(|| vec!["*".to_string()]))
}

fn is_worker(call: &Dispatch) -> bool {
    re!(r"(?i)(?:^|:)patch-worker$").is_match(call.agent_type())
}

fn row_paths(row: &Row) -> Vec<String> {
    row.get("paths").and_then(Value::as_array).into_iter().flatten().filter_map(|p| p.as_str().map(str::to_string)).collect()
}

fn row_id(row: &Row) -> &str {
    row.get("id").and_then(Value::as_str).unwrap_or("")
}

fn cap_of(cfg: &BrokerConfig) -> usize {
    if cfg.writer_cap > 0.0 {
        cfg.writer_cap as usize
    } else {
        DEFAULT_WRITER_CAP as usize
    }
}

/// The inputs of a worker judgement: `tree` is the checkout, `live` its live patch-worker rows, `cfg` its broker
/// configuration (`None` in a repo without a broker), `escaped` the maintainer's parallel tag.
pub struct WorkerQuery<'a> {
    pub tree: &'a str,
    pub live: &'a [Row],
    pub cfg: Option<&'a BrokerConfig>,
    pub escaped: bool,
}

/// The in-flight worker whose overlapping paths are the only thing wrong with the dispatch.
pub fn overlap_only_blocker<'a>(call: &Dispatch, query: &WorkerQuery<'a>) -> Option<&'a Row> {
    let cfg = query.cfg?;
    if !is_worker(call) || query.escaped {
        return None;
    }
    let mine = worker_paths(call.prompt, query.tree)?;
    if query.live.len() >= cap_of(cfg) {
        return None;
    }
    query.live.iter().find(|r| overlaps(&mine, &row_paths(r)))
}

pub fn worker_block(call: &Dispatch, query: &WorkerQuery, footer: &str) -> Option<String> {
    let cfg = query.cfg?;
    if !is_worker(call) || query.escaped {
        return None;
    }
    let cap = cap_of(cfg);
    let live = query.live;
    let mut problems = Vec::new();
    if live.len() >= cap {
        problems.push(format!("{} patch-workers are already in flight here (cap {cap}, broker.writer_cap in .ai/config.yml); collect one before dispatching another.", live.len()));
    }
    match worker_paths(call.prompt, query.tree) {
        None => problems.push("the brief declares no [paths: a, b]; name the files this worker will patch (or [paths: *] when unknown, which serialises it against every other worker).".to_string()),
        Some(mine) => {
            if let Some(clash) = live.iter().find(|r| overlaps(&mine, &row_paths(r))) {
                problems.push(format!("its [paths:] overlap in-flight worker {} ({}); jobs over one file never share a train. Wait for it or split the files.", row_id(clash), row_paths(clash).join(", ")));
            }
        }
    }
    if problems.is_empty() {
        return None;
    }
    let mut lines = vec![
        "BLOCKED: patch-worker dispatch breaks the broker discipline (KIT-T687).".to_string(),
        format!("  agent: {}   tree: {}", first(call.input, &["subagent_type", "agent_type"]), query.tree),
    ];
    lines.extend(problems.iter().map(|p| format!("  - {p}")));
    lines.push(String::new());
    lines.extend(TRAIN_RULES.map(str::to_string));
    lines.extend(["Only on the maintainer words: include [maintainer-asked-parallel: <his words>] in the prompt.".to_string(), String::new(), footer.to_string()]);
    Some(lines.join("\n"))
}

pub fn worker_advice(call: &Dispatch, cfg: Option<&BrokerConfig>) -> Option<String> {
    let cfg = cfg?;
    if !is_worker(call) {
        return None;
    }
    let mut lines: Vec<String> = TRAIN_RULES.map(str::to_string).to_vec();
    let tell = re!(r"(?i)--pin\b|\bpin\b[^.\n]{0,60}\b(?:rapid-game|submodule)\b|\b(?:rapid-game|submodule)\b[^.\n]{0,60}\bpin\b");
    if cfg.repos.iter().any(|r| r.auto_pin) && tell.is_match(call.prompt) {
        lines.push("WARNING: this brief tells the worker to pin, and auto_pin is on for a repo here: a hand --pin keeps the job out of every train. Drop the instruction.".to_string());
    }
    Some(lines.join("\n"))
}
