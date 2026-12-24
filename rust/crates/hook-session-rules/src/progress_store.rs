//! What an agent is building right now: `.ai/agents-progress.jsonl` (hooks/progress-store.mjs). Append-only rows
//! collapsed on read; every read and write fails open.

use std::fs::{create_dir_all, OpenOptions};
use std::io::Write;
use std::sync::LazyLock;

use kit_base::jspath::{self, Style};
use kit_base::jstext;
use kit_broker::slots::iso_time::date_parse;
use regex::Regex;
use serde_json::{Map, Value};

pub const PROGRESS_REL: &str = ".ai/agents-progress.jsonl";
pub const PROGRESS_STALE_MS: i64 = 2 * 60 * 60 * 1000;
pub const PROGRESS_TAIL: usize = 200;

const RUNNING: &str = "running";
const DONE: &str = "done";
const CMD_MAX: usize = 120;
const SEC_MS: i64 = 1000;
const MIN_MS: i64 = 60 * SEC_MS;
const HOUR_MS: i64 = 60 * MIN_MS;

static CARGO: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(r"^cargo[{SPACE}]+(?:\+[0-9A-Za-z_.-]+[{SPACE}]+)?(build|check|test|clippy)(?-u:\b)", SPACE = crate::JS_SPACE)).expect("a fixed pattern")
});
static TRANSCRIPT_NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?i-u:agent-)([^\r\n]+)(?i-u:\.jsonl)$").expect("a fixed pattern"));

pub type Line = Map<String, Value>;

/// The short label of a known long build ("cargo test"), else "".
pub fn match_long_running(command: &str) -> String {
    CARGO.captures(jstext::trim(command)).map_or(String::new(), |found| format!("cargo {}", &found[1]))
}

fn first_string(payload: &Value, keys: &[&str]) -> Option<String> {
    keys.iter().filter_map(|key| payload.get(*key)?.as_str()).map(jstext::trim).find(|text| !text.is_empty()).map(str::to_string)
}

/// Whose line a payload is: the agent id, the subagent transcript's name, else the session.
pub fn progress_key(payload: &Value) -> String {
    if let Some(direct) = first_string(payload, &["agent_id", "agentId", "task_id", "taskId"]) {
        return direct;
    }
    let transcript = first_string(payload, &["transcript_path"]).unwrap_or_default();
    if let Some(found) = TRANSCRIPT_NAME.captures(jspath::basename(Style::native(), &transcript)) {
        return found[1].to_string();
    }
    first_string(payload, &["session_id", "sessionId"]).unwrap_or_else(|| "session".to_string())
}

pub fn progress_path(root: &str) -> String {
    jspath::join(Style::native(), &[root, PROGRESS_REL])
}

fn clip(command: &str) -> String {
    let one = command.split(jstext::is_space).filter(|word| !word.is_empty()).collect::<Vec<_>>().join(" ");
    let units: Vec<u16> = one.encode_utf16().collect();
    if units.len() > CMD_MAX { format!("{}…", String::from_utf16_lossy(&units[..CMD_MAX - 1])) } else { one }
}

fn label_of(command: &str, label: &str) -> String {
    if label.is_empty() { match_long_running(command) } else { label.to_string() }
}

fn append(root: &str, fields: &[(&str, &str)], now_iso: &str) {
    let has = |name: &str| fields.iter().any(|(key, value)| *key == name && !value.is_empty());
    if root.is_empty() || !has("key") || !has("cmd") {
        return;
    }
    let mut row = Line::new();
    row.insert("ts".to_string(), Value::String(now_iso.to_string()));
    for (key, value) in fields {
        row.insert(key.to_string(), Value::String(value.to_string()));
    }
    let path = progress_path(root);
    let _ = create_dir_all(jspath::dirname(Style::native(), &path))
        .and_then(|()| OpenOptions::new().create(true).append(true).open(&path))
        .and_then(|mut file| file.write_all(format!("{}\n", jstext::to_json(&Value::Object(row))).as_bytes()));
}

pub fn start_progress(root: &str, key: &str, command: &str, label: &str, repo: &str, now_iso: &str) {
    let cmd = label_of(command, label);
    let raw = clip(command);
    let repo = if repo.is_empty() { root } else { repo };
    append(root, &[("key", key), ("state", RUNNING), ("cmd", &cmd), ("raw", &raw), ("startedAt", now_iso), ("repo", repo)], now_iso);
}

pub fn end_progress(root: &str, key: &str, command: &str, label: &str, now_iso: &str) {
    let cmd = label_of(command, label);
    append(root, &[("key", key), ("state", DONE), ("cmd", &cmd)], now_iso);
}

/// Ends every line the key still owns.
pub fn sweep_progress(root: &str, key: &str, now_ms: i64, now_iso: &str) {
    if key.is_empty() {
        return;
    }
    for row in read_progress(root, now_ms) {
        if text(&row, "key") == key {
            append(root, &[("key", key), ("state", DONE), ("cmd", &shown(row.get("cmd")))], now_iso);
        }
    }
}

fn text<'a>(row: &'a Line, key: &str) -> &'a str {
    row.get(key).and_then(Value::as_str).unwrap_or("")
}

/// A value as a template literal writes it.
fn shown(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(text)) => text.clone(),
        Some(other) => jstext::to_json(other),
        None => "undefined".to_string(),
    }
}

fn truthy(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null | Value::Bool(false)) => false,
        Some(Value::String(text)) => !text.is_empty(),
        Some(Value::Number(number)) => number.as_f64() != Some(0.0),
        Some(_) => true,
    }
}

/// The commands running now: the latest row per (key, cmd), still running and young enough to believe.
pub fn read_progress(root: &str, now_ms: i64) -> Vec<Line> {
    let Ok(bytes) = std::fs::read(progress_path(root)) else { return Vec::new() };
    let content = String::from_utf8_lossy(&bytes);
    let lines: Vec<&str> = content.split('\n').filter(|line| !line.is_empty()).collect();
    let mut merged: Vec<(String, Line)> = Vec::new();
    for line in &lines[lines.len().saturating_sub(PROGRESS_TAIL)..] {
        let Ok(Value::Object(row)) = serde_json::from_str::<Value>(line) else { continue };
        if !truthy(row.get("key")) || !truthy(row.get("cmd")) {
            continue;
        }
        let id = format!("{} {}", shown(row.get("key")), shown(row.get("cmd")));
        match merged.iter_mut().find(|(known, _)| *known == id) {
            Some((_, held)) => held.extend(row),
            None => merged.push((id, row)),
        }
    }
    merged.into_iter().map(|(_, row)| row).filter(|row| text(row, "state") == RUNNING && age(row, now_ms) < PROGRESS_STALE_MS).collect()
}

/// The agent's live line, the newest when it has two.
pub fn progress_for<'a>(rows: &'a [Line], agent_id: &str) -> Option<&'a Line> {
    if agent_id.is_empty() {
        return None;
    }
    rows.iter().rev().find(|row| text(row, "key") == agent_id)
}

/// "cargo test (6m)".
pub fn format_progress(row: &Line, now_ms: i64) -> String {
    format!("{} ({})", shown(row.get("cmd")), elapsed(age(row, now_ms)))
}

fn rounded(value: i64, unit: i64) -> i64 {
    (value + unit / 2) / unit
}

fn elapsed(ms: i64) -> String {
    if ms < MIN_MS {
        return format!("{}s", rounded(ms, SEC_MS));
    }
    if ms < HOUR_MS {
        return format!("{}m", rounded(ms, MIN_MS));
    }
    format!("{}h{}m", ms / HOUR_MS, rounded(ms % HOUR_MS, MIN_MS))
}

fn age(row: &Line, now_ms: i64) -> i64 {
    let stamp = if truthy(row.get("startedAt")) { row.get("startedAt") } else { row.get("ts") };
    stamp.and_then(Value::as_str).and_then(date_parse).map_or(0, |at| (now_ms - at).max(0))
}
