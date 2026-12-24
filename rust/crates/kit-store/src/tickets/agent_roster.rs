//! The delegated-agent roster (hooks/lib/agent-roster.mjs): append-only JSON lines at `.ai/agents.jsonl`; the latest
//! row per id wins and a terminal status is never undone.

use std::collections::HashMap;
use std::fs;
use std::io::Write;

use kit_base::jspath::{self, Style};
use kit_base::{jstext, Env};
use serde_json::{Map, Value};

use super::anchor_guard::{assert_safe_anchor, is_link};
use super::dispatch_ladder::Ladder;
use crate::registry::{project_ai_dir, read_registry, registry_path};
use crate::store_link::checkout_of_store_root;
use crate::unbounded::unbounded_ai_dir;
use super::js_text::{date_parse, iso_string, locale_compare};
use super::model_tag::model_display;

pub const AGENT_ROSTER_REL: &str = ".ai/agents.jsonl";
/// An in-flight row older than this is uncollected.
pub const AGENT_STALE_MS: i64 = 30 * 60 * 1000;
pub const AGENT_ROSTER_TAIL: usize = 400;
pub const AGENT_TERMINAL: &[&str] = &["done", "error", "collected", "merged", "killed", "stale"];

pub type Row = Map<String, Value>;

pub fn agents_path(root: &str) -> String {
    jspath::join(Style::native(), &[root, AGENT_ROSTER_REL])
}

fn truthy(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

fn text<'a>(row: &'a Row, key: &str) -> &'a str {
    row.get(key).and_then(Value::as_str).unwrap_or("")
}

pub fn is_terminal(row: &Row) -> bool {
    AGENT_TERMINAL.contains(&text(row, "status"))
}

/// Is the roster safe to append to: the file is no link, and `.ai` is none or leads to this project's configured store.
fn roster_writable(root: &str, env: &Env) -> bool {
    let store = jspath::join(Style::native(), &[root, ".ai"]);
    if is_link(&agents_path(root)) {
        return false;
    }
    if !is_link(&store) {
        return true;
    }
    let registry_file = registry_path(env);
    let registry = read_registry(&registry_file);
    if assert_safe_anchor(root, &registry, Some(&unbounded_ai_dir(env, root))).is_ok() {
        return true;
    }
    // A store root beside the registry holds only the link to its project's store.
    let configured = || project_ai_dir(jspath::basename(Style::native(), root), &registry);
    checkout_of_store_root(root, &registry, &registry_file) != root
        && jspath::realpath(&store).is_some_and(|real| jspath::realpath(&configured()) == Some(real))
}

/// Appends one row, stamping `ts` and `modelLabel`. Best-effort, and never through a link (`roster_writable`).
pub fn record_agent(root: &str, record: &Row, now_ms: i64, ladder: Option<&Ladder>, env: &Env) {
    if root.is_empty() || !roster_writable(root, env) {
        return;
    }
    let label = if truthy(record.get("modelLabel")) {
        record["modelLabel"].clone()
    } else {
        let display = model_display(text(record, "model"), ladder);
        let display = if display.is_empty() { model_display(text(record, "resolvedModel"), ladder) } else { display };
        Value::from(display)
    };
    let mut row = Row::new();
    row.insert("ts".into(), Value::from(iso_string(now_ms)));
    row.extend(record.clone());
    if truthy(Some(&label)) {
        row.insert("modelLabel".into(), label);
    }
    let path = agents_path(root);
    if fs::create_dir_all(jspath::dirname(Style::native(), &path)).is_err() {
        return;
    }
    if let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = file.write_all(format!("{}\n", jstext::to_json(&Value::Object(row))).as_bytes());
    }
}

/// Appends a new row for `id` carrying `patch`.
pub fn update_agent(root: &str, id: &Value, patch: &Row, now_ms: i64, ladder: Option<&Ladder>, env: &Env) {
    if !truthy(Some(id)) {
        return;
    }
    let mut record = Row::new();
    record.insert("id".into(), id.clone());
    record.extend(patch.clone());
    record_agent(root, &record, now_ms, ladder, env);
}

fn merge(previous: Option<&Row>, row: Row, first_seen: &Value) -> Row {
    let mut merged = previous.cloned().unwrap_or_default();
    merged.extend(row.clone());
    merged.insert("firstSeen".into(), first_seen.clone());
    let Some(previous) = previous else { return merged };
    let keep_ts = |merged: &mut Row| match previous.get("ts") {
        Some(ts) => {
            merged.insert("ts".into(), ts.clone());
        }
        None => {
            merged.shift_remove("ts");
        }
    };
    if is_terminal(previous) && !is_terminal(&row) {
        merged.insert("status".into(), previous["status"].clone());
        keep_ts(&mut merged);
        if let Some(source) = previous.get("source").filter(|s| truthy(Some(s))) {
            merged.insert("source".into(), source.clone());
        }
    }
    if truthy(row.get("resumed")) {
        keep_ts(&mut merged);
        match row.get("ts") {
            Some(ts) => {
                merged.insert("resumedAt".into(), ts.clone());
            }
            None => {
                merged.shift_remove("resumedAt");
            }
        }
    }
    merged
}

/// The reconciliation of rows whose agent died (hooks/lib/agent-reconcile.mjs): returns the verdict rows it wrote.
pub type Reconcile<'a> = &'a mut dyn FnMut(&[Row]) -> Vec<Row>;

/// The latest merged row per id among the last `tail` lines, oldest delegation first. `None` reads without reconciling.
pub fn read_agents(root: &str, tail: usize, reconcile: Option<Reconcile>) -> Vec<Row> {
    let Ok(bytes) = fs::read(agents_path(root)) else { return Vec::new() };
    let content = String::from_utf8_lossy(&bytes);
    let lines: Vec<&str> = content.split('\n').filter(|line| !line.is_empty()).collect();
    let mut order: Vec<(Row, Value)> = Vec::new();
    let mut by_id: HashMap<String, usize> = HashMap::new();
    for line in &lines[lines.len().saturating_sub(tail)..] {
        let Ok(Value::Object(row)) = serde_json::from_str::<Value>(line) else { continue };
        if !truthy(row.get("id")) {
            continue;
        }
        let key = jstext::to_json(&row["id"]);
        match by_id.get(&key) {
            Some(&at) => {
                let merged = merge(Some(&order[at].0), row, &order[at].1);
                order[at].0 = merged;
            }
            None => {
                let first_seen = row.get("ts").filter(|ts| truthy(Some(ts))).cloned().unwrap_or_else(|| Value::from(""));
                by_id.insert(key, order.len());
                order.push((merge(None, row, &first_seen), first_seen));
            }
        }
    }
    let mut rows: Vec<Row> = order.into_iter().map(|(row, _)| row).collect();
    rows.sort_by(|a, b| locale_compare(text(a, "firstSeen"), text(b, "firstSeen")));
    let Some(reconcile) = reconcile else { return rows };
    let verdicts = reconcile(&rows);
    for row in &mut rows {
        if let Some(verdict) = verdicts.iter().find(|v| v.get("id") == row.get("id")) {
            *row = verdict.clone();
        }
    }
    rows
}

/// Ends a live row with `patch`; false when there is none or it already ended.
pub fn end_agent(root: &str, id: &Value, patch: &Row, now_ms: i64, ladder: Option<&Ladder>, env: &Env) -> bool {
    if !truthy(Some(id)) {
        return false;
    }
    let rows = read_agents(root, AGENT_ROSTER_TAIL, None);
    let Some(row) = rows.iter().find(|r| r.get("id") == Some(id)).filter(|r| !is_terminal(r)) else {
        return false;
    };
    let mut full = Row::new();
    if let Some(model) = row.get("model").filter(|m| truthy(Some(m))) {
        full.insert("model".into(), model.clone());
    }
    full.extend(patch.clone());
    update_agent(root, id, &full, now_ms, ladder, env);
    true
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Partition {
    pub in_flight: Vec<Row>,
    pub finished: Vec<Row>,
    pub stale: Vec<Row>,
}

pub fn partition_agents(rows: Vec<Row>, now_ms: i64) -> Partition {
    let (finished, in_flight): (Vec<Row>, Vec<Row>) = rows.into_iter().partition(is_terminal);
    let age = |row: &Row| {
        let seen = Some(text(row, "firstSeen")).filter(|s| !s.is_empty()).unwrap_or_else(|| text(row, "ts"));
        date_parse(seen).map_or(0, |t| now_ms - t)
    };
    let stale = in_flight.iter().filter(|row| age(row) >= AGENT_STALE_MS).cloned().collect();
    Partition { in_flight, finished, stale }
}
