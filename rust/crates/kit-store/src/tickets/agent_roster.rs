//! The delegated-agent roster (hooks/lib/agent-roster.mjs): append-only JSON lines at `.ai/agents.jsonl`; the latest
//! row per id wins and a terminal status is never undone.

use std::collections::HashMap;
use std::fs;
use std::io::{Read, Seek, SeekFrom, Write};

use kit_base::file_memo::FileMemo;
use kit_base::jspath::{self, Style};
use kit_base::{jstext, Env};
use serde_json::{Map, Value};

use super::anchor_guard::{assert_safe_anchor, is_link};
use super::dispatch_ladder::Ladder;
use crate::registry::{read_registry, registry_path};
use crate::unbounded::unbounded_ai_dir;
use super::js_text::{date_parse, iso_string, locale_compare};
use super::model_tag::model_display;

pub const AGENT_ROSTER_REL: &str = ".ai/agents.jsonl";
/// An in-flight row older than this is uncollected.
pub const AGENT_STALE_MS: i64 = 30 * 60 * 1000;
pub const AGENT_ROSTER_TAIL: usize = 400;
/// What is read first of the list's end; more when it holds too few lines.
const TAIL_BYTES: u64 = 256 * 1024;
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
    assert_safe_anchor(root, &read_registry(&registry_file), &registry_file, Some(&unbounded_ai_dir(env, root))).is_ok()
}

/// [`append_row`] for a caller that goes on without the row.
pub fn record_agent(root: &str, record: &Row, now_ms: i64, ladder: Option<&Ladder>, env: &Env) {
    let _ = append_row(root, record, now_ms, ladder, env);
}

/// Appends one row, stamping `ts` and `modelLabel`, never through a link (`roster_writable`). `Err` says why it is not
/// in the list.
pub fn append_row(root: &str, record: &Row, now_ms: i64, ladder: Option<&Ladder>, env: &Env) -> Result<(), String> {
    if root.is_empty() {
        return Err("the agent list has no project folder".to_string());
    }
    let path = agents_path(root);
    if !roster_writable(root, env) {
        return Err(format!("{path} was not written: it is a link, or .ai leads to a store the registry does not name for this checkout"));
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
    let line = format!("{}\n", jstext::to_json(&Value::Object(row)));
    let write = || {
        fs::create_dir_all(jspath::dirname(Style::native(), &path))?;
        fs::OpenOptions::new().create(true).append(true).open(&path)?.write_all(line.as_bytes())
    };
    write().map_err(|error| format!("{path} was not written: {error}"))
}

/// `patch` as a row of the agent `id`.
pub fn updated_row(id: &Value, patch: &Row) -> Row {
    let mut record = Row::new();
    record.insert("id".into(), id.clone());
    record.extend(patch.clone());
    record
}

/// Appends a new row for `id` carrying `patch`.
pub fn update_agent(root: &str, id: &Value, patch: &Row, now_ms: i64, ladder: Option<&Ladder>, env: &Env) {
    if !truthy(Some(id)) {
        return;
    }
    record_agent(root, &updated_row(id, patch), now_ms, ladder, env);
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

/// The end of the file, from a line's start, holding its last `tail` lines or all of it. The list only grows, so the
/// whole of it is never read for a few hundred rows.
fn last_lines(path: &str, tail: usize) -> std::io::Result<String> {
    let mut file = fs::File::open(path)?;
    let size = file.metadata()?.len();
    let mut length = TAIL_BYTES;
    loop {
        let from = size.saturating_sub(length);
        file.seek(SeekFrom::Start(from))?;
        let mut bytes = Vec::new();
        (&file).take(size - from).read_to_end(&mut bytes)?;
        let whole = if from == 0 { 0 } else { bytes.iter().position(|b| *b == b'\n').map_or(bytes.len(), |at| at + 1) };
        let lines = bytes[whole..].split(|b| *b == b'\n').filter(|line| !line.is_empty()).count();
        if from == 0 || lines >= tail {
            return Ok(String::from_utf8_lossy(&bytes[whole..]).into_owned());
        }
        length *= 2;
    }
}

/// The latest merged row per id among the last `tail` lines, oldest delegation first. `None` reads without reconciling.
pub fn read_agents(root: &str, tail: usize, reconcile: Option<Reconcile>) -> Vec<Row> {
    let mut rows = listed(&agents_path(root), tail);
    let Some(reconcile) = reconcile else { return rows };
    let verdicts = reconcile(&rows);
    for row in &mut rows {
        if let Some(verdict) = verdicts.iter().find(|v| v.get("id") == row.get("id")) {
            *row = verdict.clone();
        }
    }
    rows
}

/// The rows as the file holds them. The usual tail is kept while the file stays the same: one run of a hook asks several
/// times.
fn listed(path: &str, tail: usize) -> Vec<Row> {
    static LISTS: FileMemo<Vec<Row>> = FileMemo::new();
    let parse = || last_lines(path, tail).map(|content| merged_rows(&content, tail));
    if tail != AGENT_ROSTER_TAIL {
        return parse().unwrap_or_default();
    }
    LISTS.try_get(path, parse).map(|rows| rows.to_vec()).unwrap_or_default()
}

fn merged_rows(content: &str, tail: usize) -> Vec<Row> {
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
    rows
}

/// The row that ends the live agent `id` with `patch`; `None` when there is none or it already ended.
pub fn ending_row(root: &str, id: &Value, patch: &Row) -> Option<Row> {
    let rows = read_agents(root, AGENT_ROSTER_TAIL, None);
    let row = rows.iter().find(|r| truthy(Some(id)) && r.get("id") == Some(id)).filter(|r| !is_terminal(r))?;
    let mut full = Row::new();
    if let Some(model) = row.get("model").filter(|m| truthy(Some(m))) {
        full.insert("model".into(), model.clone());
    }
    full.extend(patch.clone());
    Some(updated_row(id, &full))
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
