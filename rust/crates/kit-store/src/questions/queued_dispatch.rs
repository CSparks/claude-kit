//! A dispatch refused only because its `[paths:]` overlap an in-flight worker waits behind that worker as a durable row in
//! `<root>/.ai/queued-dispatch.jsonl` (hooks/lib/queued-dispatch.mjs).

use std::fs::{self, OpenOptions};
use std::io::Write;

use kit_base::gate_dry_flag::is_gate_dry_run;
use kit_base::jspath::{self, Style};
use kit_base::{jstext, Env};
use serde_json::{json, Map, Value};

use super::js;

pub const QUEUE_REL: &str = ".ai/queued-dispatch.jsonl";
const BRIEF_MAX: usize = 6000;

pub struct Queued<'a> {
    pub tickets: &'a [String],
    pub blocked_by: &'a str,
    pub scope: &'a str,
    pub brief: &'a str,
}

fn queue_file(root: &str) -> String {
    jspath::join(Style::native(), &[root, QUEUE_REL])
}

/// The queued row's id: one row per blocker and ticket set. `now_iso` is the time as `toISOString` writes it.
pub fn queue_dispatch(root: &str, row: &Queued, now_iso: &str, env: &Env) -> String {
    let mut sorted: Vec<&str> = row.tickets.iter().map(String::as_str).collect();
    sorted.sort_by(|a, b| jstext::cmp_utf16(a, b));
    let tickets = sorted.join("+");
    let id = format!("q-{}-{}", row.blocked_by, if tickets.is_empty() { "none" } else { &tickets });
    if is_gate_dry_run(env) {
        return id;
    }
    let file = queue_file(root);
    let line = jstext::to_json(&json!({
        "ts": now_iso, "id": id, "tickets": row.tickets, "blockedBy": row.blocked_by, "scope": row.scope,
        "brief": js::utf16_prefix(row.brief, BRIEF_MAX),
    }));
    // The guard still refuses when the write fails; the row is a recovery aid.
    let _ = fs::create_dir_all(jspath::dirname(Style::native(), &file))
        .and_then(|()| OpenOptions::new().append(true).create(true).open(&file))
        .and_then(|mut f| f.write_all(format!("{line}\n").as_bytes()));
    id
}

/// The rows, newest brief per id, oldest first.
pub fn read_queued(root: &str) -> Vec<Value> {
    let Ok(bytes) = fs::read(queue_file(root)) else {
        return Vec::new();
    };
    let mut rows: Vec<(Option<Value>, Map<String, Value>)> = Vec::new();
    for line in String::from_utf8_lossy(&bytes).split('\n') {
        let Ok(Value::Object(row)) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let id = row.get("id").cloned();
        match rows.iter_mut().find(|(seen, _)| *seen == id) {
            Some((_, merged)) => merged.extend(row),
            None => rows.push((id, row)),
        }
    }
    rows.into_iter().map(|(_, row)| Value::Object(row)).collect()
}
