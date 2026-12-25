//! `shared-tree-dispatch` (hooks/dispatch-shared-tree.mjs): a writer dispatched while another is in flight in the
//! checkout declares `[paths:]`, and is refused only when those overlap an in-flight writer's.

use hook_dispatch_rules::dispatch_worker::worker_paths;
use hook_dispatch_rules::gate_protocol::SHARED_TREE_CHECK;
use kit_base::jstext;
use kit_store::frameworks::path_overlap::overlaps;
use kit_store::questions::dispatch_target::dispatch_target;
use kit_store::tickets::agent_roster::Row;
use kit_store::tickets::js_text::date_parse;
use serde_json::Value;

use crate::facts::Facts;
use crate::text::head16;

const MS_PER_MIN: f64 = 60_000.0;
const ROSTER_TASK_CHARS: usize = 80;
const UNKNOWN: &str = "*";

/// A field as a template string prints it, "" for one JavaScript counts as absent.
fn printed(row: &Row, key: &str) -> String {
    match row.get(key) {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Number(n)) if n.as_f64() != Some(0.0) => jstext::number_text(n.as_f64().unwrap_or_default()),
        _ => String::new(),
    }
}

fn or(text: String, other: &str) -> String {
    if text.is_empty() {
        other.to_string()
    } else {
        text
    }
}

fn paths_of(row: &Row) -> Vec<String> {
    row.get("paths").and_then(Value::as_array).into_iter().flatten().filter_map(|p| p.as_str().map(str::to_string)).collect()
}

fn minutes_ago(row: &Row, now_ms: i64) -> String {
    let seen = or(printed(row, "firstSeen"), &printed(row, "ts"));
    let minutes = date_parse(&seen).map_or(0.0, |at| ((now_ms - at) as f64 / MS_PER_MIN + 0.5).floor().max(0.0));
    jstext::number_text(minutes)
}

fn row_line(row: &Row, now_ms: i64) -> String {
    let paths = match row.get("paths").and_then(Value::as_array) {
        Some(_) => format!(", paths {}", paths_of(row).join(", ")),
        None => String::new(),
    };
    let task = or(printed(row, "task"), "(no description)");
    format!(
        "    • {} ({}, {}m ago{paths}) — {}",
        printed(row, "id"),
        or(printed(row, "scope"), "general"),
        minutes_ago(row, now_ms),
        head16(&task, ROSTER_TASK_CHARS)
    )
}

pub(crate) fn shared_tree_block(facts: &Facts) -> Option<String> {
    if facts.isolated() || facts.parallel_asked() || facts.read_only() || facts.excluded(SHARED_TREE_CHECK) {
        return None;
    }
    let writers = facts.live_writers();
    if writers.is_empty() {
        return None;
    }
    let target = dispatch_target(facts.root, facts.input, &facts.call.env);
    let mine = worker_paths(facts.prompt, &target.root);
    let declared = mine.filter(|paths| !paths.iter().any(|p| p == UNKNOWN));
    let shown: Vec<&Row> = match &declared {
        Some(mine) => writers.iter().filter(|row| overlaps(mine, &paths_of(row))).collect(),
        None => writers.iter().collect(),
    };
    if declared.is_some() && shown.is_empty() {
        return None;
    }
    let cause = match &declared {
        None => "this dispatch declares no [paths: ...] (or [paths: *], which overlaps everyone)".to_string(),
        Some(mine) => format!("its [paths: {}] overlap an in-flight writer's", mine.join(", ")),
    };
    let mut lines = vec![
        format!("BLOCKED: {} read/write agent(s) already in flight in this working tree, and {cause}.", writers.len()),
        format!("  agent: {}   tree: {} (from {})   roster: .ai/agents.jsonl", facts.label, target.root, target.source),
    ];
    lines.extend(shown.iter().map(|row| row_line(row, facts.call.clock.now_ms)));
    lines.extend(
        [
            "",
            "Several writers share one checkout. Only two things are guarded: no two writers on one file, and no write into",
            "the files a running build compiles. Both are checked at write time, per file and per build; the paths below only",
            "let this dispatch be refused early.",
            "",
            "Fix — pick one (never a worktree or second checkout — KIT-D074):",
            if declared.is_none() {
                "  • declare what this agent edits: add [paths: <repo-relative files or folders, comma separated>] to the prompt;"
            } else {
                "  • choose [paths:] that avoid the files above, or wait for that agent and hand THAT agent the next ticket (warm build);"
            },
            "  • a writer above that is dead (stopped, crashed, killed by a limit): the main thread ends its row and frees its claims",
            "    with `claims --release <agent id> --reason \"<why>\"`;",
            "  • research only: a READ-ONLY agent type (claude-kit:researcher, claude-kit:analyst, Explore, Plan), or",
            "    [read-only: <reason>] on a writer-capable type — also for an artifact agent that writes only the scratchpad;",
            "  • writing in a DIFFERENT git checkout: add [tree: <absolute path of its root>] (a path that is not a git root is ignored);",
            "  • overlapping paths on purpose, only on the maintainer words: [maintainer-asked-parallel: <his words>].",
            "",
        ]
        .map(str::to_string),
    );
    lines.push(facts.footer(SHARED_TREE_CHECK));
    Some(lines.join("\n"))
}
