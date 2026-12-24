//! The machine-local record of audited questionnaires (hooks/lib/question-audits.mjs), one JSON line per call in
//! `<claude home>/claude-kit-state/question-audits.jsonl`, trimmed to its newest lines.

use std::collections::{HashMap, HashSet};
use std::fs::{self, OpenOptions};
use std::io::Write;

use kit_base::jspath::{self, Style};
use kit_base::time::MS_PER_DAY;
use kit_base::{jsjson, jstext, Env};
use kit_store::questions::reap_state::state_dir;
use serde_json::{Map, Value};

const FILE: &str = "question-audits.jsonl";
const MAX_LINES: usize = 2000;

/// Thin summaries of one session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Misses {
    pub session: String,
    pub count: u64,
}

fn path(env: &Env) -> Option<String> {
    state_dir(env).ok().map(|dir| jspath::join(Style::native(), &[&dir, FILE]))
}

/// The JSON lines of a state file; an unreadable file holds none and a broken line is skipped.
pub(crate) fn read_lines(file: Option<&str>) -> Vec<Value> {
    let Some(bytes) = file.and_then(|p| fs::read(p).ok()) else {
        return Vec::new();
    };
    String::from_utf8_lossy(&bytes).split('\n').filter_map(|line| jsjson::parse(line).ok()).collect()
}

/// Appends one entry and trims the file to its newest `max` lines. Best effort.
pub(crate) fn append_line(file: &str, entry: &Value, max: usize) {
    let line = format!("{}\n", jstext::to_json(entry));
    if OpenOptions::new().append(true).create(true).open(file).and_then(|mut f| f.write_all(line.as_bytes())).is_err() {
        return;
    }
    let entries = read_lines(Some(file));
    if entries.len() > max {
        let kept: String = entries[entries.len() - max..].iter().map(|e| format!("{}\n", jstext::to_json(e))).collect();
        let _ = fs::write(file, kept);
    }
}

/// Appends one line; an empty `parts` records a sound summary. Best effort.
pub fn record_audit(env: &Env, now_ms: i64, session: &str, project: &str, call: Option<&str>, parts: &[String]) {
    let Some(file) = path(env) else {
        return;
    };
    let mut entry = Map::new();
    entry.insert("at".into(), now_ms.into());
    entry.insert("session".into(), session.into());
    entry.insert("project".into(), project.into());
    if let Some(call) = call {
        entry.insert("call".into(), call.into());
    }
    entry.insert("parts".into(), parts.into());
    append_line(&file, &Value::Object(entry), MAX_LINES);
}

/// Every recorded call id.
pub fn audited_calls(env: &Env) -> HashSet<String> {
    read_lines(path(env).as_deref()).iter().filter_map(|e| e.get("call")?.as_str().map(str::to_string)).collect()
}

/// Thin summaries per session in the last `days`, most first.
pub fn misses_since(env: &Env, project: &str, days: i64, now_ms: i64) -> Vec<Misses> {
    let since = now_ms - days * MS_PER_DAY;
    let mut counts: Vec<Misses> = Vec::new();
    let mut at: HashMap<String, usize> = HashMap::new();
    for entry in read_lines(path(env).as_deref()) {
        let old = entry.get("at").and_then(Value::as_f64).is_some_and(|t| t < since as f64);
        let thin = entry.get("parts").and_then(Value::as_array).is_some_and(|parts| !parts.is_empty());
        if entry.get("project").and_then(Value::as_str) != Some(project) || old || !thin {
            continue;
        }
        let session = entry.get("session").and_then(Value::as_str).unwrap_or("").to_string();
        let slot = *at.entry(session.clone()).or_insert_with(|| {
            counts.push(Misses { session, count: 0 });
            counts.len() - 1
        });
        counts[slot].count += 1;
    }
    counts.sort_by_key(|m| std::cmp::Reverse(m.count));
    counts
}
