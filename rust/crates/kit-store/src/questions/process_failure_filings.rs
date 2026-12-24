//! The machine-local record of process failures a gate filed itself (hooks/lib/process-failure-filings.mjs). A dispatch at
//! a Stop settles every filing of the session made before it.

use std::fs::{self, OpenOptions};
use std::io::Write;

use kit_base::jspath::{self, Style};
use kit_base::{jstext, Env};
use serde_json::{json, Value};

use super::reap_state::state_dir;

const FILE: &str = "process-failure-filings.jsonl";
const MAX_LINES: usize = 2000;

fn path(env: &Env) -> std::io::Result<String> {
    Ok(jspath::join(Style::native(), &[&state_dir(env)?, FILE]))
}

fn read_entries(env: &Env) -> Vec<Value> {
    let Some(bytes) = path(env).ok().and_then(|p| fs::read(p).ok()) else {
        return Vec::new();
    };
    String::from_utf8_lossy(&bytes).split('\n').filter_map(|line| serde_json::from_str(line).ok()).collect()
}

fn lines_of(entries: &[Value]) -> String {
    entries.iter().map(|e| format!("{}\n", jstext::to_json(e))).collect()
}

/// The record is best-effort: a failed write is silent.
fn append(entry: &Value, env: &Env) {
    let Ok(file) = path(env) else { return };
    let line = lines_of(std::slice::from_ref(entry));
    if OpenOptions::new().append(true).create(true).open(&file).and_then(|mut f| f.write_all(line.as_bytes())).is_err() {
        return;
    }
    let entries = read_entries(env);
    if entries.len() > MAX_LINES {
        let _ = fs::write(&file, lines_of(&entries[entries.len() - MAX_LINES..]));
    }
}

fn truthy(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64() != Some(0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

fn session_of(entry: &Value) -> Option<&str> {
    entry.get("session").and_then(Value::as_str)
}

fn at_of(entry: &Value) -> f64 {
    entry.get("at").and_then(Value::as_f64).unwrap_or(f64::NAN)
}

/// Every filing, any session.
pub fn filing_entries(env: &Env) -> Vec<Value> {
    read_entries(env).into_iter().filter(|e| !truthy(e.get("settled")) && truthy(e.get("gate"))).collect()
}

pub fn record_filing(session: &str, gate: &str, id: &str, now_ms: i64, env: &Env) {
    if session.is_empty() {
        return;
    }
    append(&json!({ "at": now_ms, "session": session, "gate": gate, "id": id }), env);
}

/// Marks every filing of the session so far as answered by a dispatch.
pub fn settle_filings(session: &str, now_ms: i64, env: &Env) {
    if session.is_empty() || pending_filings(session, env).is_empty() {
        return;
    }
    append(&json!({ "at": now_ms, "session": session, "settled": true }), env);
}

/// `{ at, gate, id }` of each filing of the session since its last settle, oldest first.
pub fn pending_filings(session: &str, env: &Env) -> Vec<Value> {
    let mine: Vec<Value> = read_entries(env).into_iter().filter(|e| session_of(e) == Some(session)).collect();
    let settled_at = mine
        .iter()
        .filter(|e| truthy(e.get("settled")))
        .map(at_of)
        .fold(0.0_f64, |max, at| if at.is_nan() || at > max { at } else { max });
    mine.iter()
        .filter(|e| !truthy(e.get("settled")) && at_of(e) > settled_at)
        .map(|e| {
            let kept = ["at", "gate", "id"].iter().filter_map(|key| e.get(*key).map(|v| (key.to_string(), v.clone())));
            Value::Object(kept.collect())
        })
        .collect()
}
