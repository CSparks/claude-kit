//! A SendMessage that resumes a retired worker and names its ticket takes the handoff over (hooks/lib/reopened.mjs).
//! `<root>/.ai/reopened.jsonl` holds append-only rows `{ ts, agent, tickets, handoffs }`.

use std::fs::{create_dir_all, OpenOptions};
use std::io::Write;

use kit_base::jspath::{self, Style};
use kit_base::jstext;
use kit_broker::slots::finished_ack::same_agent;
use kit_broker::slots::iso_time::date_parse;
use kit_store::dispatch::Row;
use serde_json::{json, Map, Value};

pub const SILENT_MS: i64 = 30 * 60 * 1000;
const REOPENED_REL: &str = ".ai/reopened.jsonl";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reopen {
    Active,
    Silent,
}

fn file_of(root: &str) -> String {
    jspath::join(Style::native(), &[root, REOPENED_REL])
}

/// Appends one row; never fails. `handoffs` is each ticket's Handoff block count at resume time.
pub fn record_reopen(root: &str, agent: &str, tickets: &[String], handoffs: &[(String, usize)], now_iso: &str) {
    if agent.is_empty() || tickets.is_empty() {
        return;
    }
    let counts: Map<String, Value> = handoffs.iter().map(|(ticket, count)| (ticket.clone(), json!(count))).collect();
    let row = json!({ "ts": now_iso, "agent": agent, "tickets": tickets, "handoffs": counts });
    let file = file_of(root);
    // A failed write never blocks a resume.
    let _ = create_dir_all(jspath::dirname(Style::native(), &file))
        .and_then(|()| OpenOptions::new().create(true).append(true).open(&file))
        .and_then(|mut out| out.write_all(format!("{}\n", jstext::to_json(&row)).as_bytes()));
}

/// Every row, or none when any line cannot be read.
fn read_reopens(root: &str) -> Vec<Value> {
    let Ok(bytes) = std::fs::read(file_of(root)) else { return Vec::new() };
    let rows: Result<Vec<Value>, _> = String::from_utf8_lossy(&bytes).split('\n').filter(|l| !l.is_empty()).map(kit_base::jsjson::parse).collect();
    rows.unwrap_or_default()
}

fn text<'a>(row: &'a Value, key: &str) -> &'a str {
    row.get(key).and_then(Value::as_str).unwrap_or("")
}

fn names(row: &Value, agent: &Row, ticket: &str) -> bool {
    let id = agent.get("id").and_then(Value::as_str).unwrap_or("");
    same_agent(text(row, "agent"), id) && row.get("tickets").and_then(Value::as_array).is_some_and(|t| t.iter().any(|v| v == ticket))
}

/// A resume named the ticket with `count` or more Handoff blocks on record.
pub fn resume_covers(root: &str, row: &Row, ticket: &str, count: usize) -> bool {
    read_reopens(root)
        .iter()
        .any(|r| names(r, row, ticket) && r.get("handoffs").and_then(|h| h.get(ticket)).and_then(Value::as_f64).is_some_and(|n| n >= count as f64))
}

/// `None` when no resume after `since` named the ticket.
pub fn reopen_state(root: &str, row: &Row, ticket: &str, now_ms: i64, since: &str) -> Option<Reopen> {
    let reopens = read_reopens(root);
    let mut latest: Option<&Value> = None;
    for candidate in reopens.iter().filter(|r| names(r, row, ticket) && jstext::cmp_utf16(text(r, "ts"), since).is_gt()) {
        if latest.is_none_or(|held| jstext::cmp_utf16(text(candidate, "ts"), text(held, "ts")).is_gt()) {
            latest = Some(candidate);
        }
    }
    let at = date_parse(text(latest?, "ts"));
    let output = row.get("outputFile").and_then(Value::as_str).and_then(|path| kit_base::local_files::metadata(path).ok()).map_or(0.0, |m| kit_base::stat_cache::mtime_ms(&m));
    // An unreadable time never reads as silent.
    let silent = at.is_some_and(|at| now_ms as f64 - (at as f64).max(output) > SILENT_MS as f64);
    Some(if silent { Reopen::Silent } else { Reopen::Active })
}
