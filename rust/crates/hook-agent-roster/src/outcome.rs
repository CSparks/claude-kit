//! What a finished delegation cost (hooks/agent-outcome.mjs), and the ledger row that keeps it
//! (hooks/lib/dispatch-ledger.mjs). Only the fields the source carries are set.

use std::collections::HashSet;
use std::fs;
use std::io::Write;

use kit_base::jspath::{self, Style};
use kit_base::jstext;
use kit_store::dispatch::dispatch_outcomes::family_of;
use kit_store::tickets::agent_roster::Row;
use kit_store::tickets::js_text::{date_parse, iso_string};
use serde_json::{Number, Value};

const MAX_TRANSCRIPT_BYTES: u64 = 64 * 1024 * 1024;
const OUTCOMES_REL: &str = ".ai/dispatch-outcomes.jsonl";
const FAILED_STATUS: [&str; 5] = ["fail", "error", "cancel", "abort", "timeout"];

/// The outcome of a synchronous agent's tool response.
pub fn from_response(response: &Value) -> Row {
    let mut out = Row::new();
    if let Some(model) = response.get("resolvedModel").and_then(Value::as_str).filter(|m| !m.is_empty()) {
        out.insert("resolvedModel".into(), model.into());
    }
    for (name, from) in [("durationMs", "totalDurationMs"), ("tokens", "totalTokens"), ("toolCalls", "totalToolUseCount")] {
        if let Some(number @ Value::Number(_)) = response.get(from) {
            out.insert(name.into(), number.clone());
        }
    }
    out
}

fn whole(n: f64) -> Value {
    if n.fract() == 0.0 && n.abs() < 9e15 {
        Value::from(n as i64)
    } else {
        Number::from_f64(n).map_or(Value::Null, Value::Number)
    }
}

fn count(usage: &Value, key: &str) -> f64 {
    usage.get(key).and_then(Value::as_f64).unwrap_or(0.0)
}

fn usage_total(usage: &Value) -> f64 {
    ["input_tokens", "cache_creation_input_tokens", "cache_read_input_tokens", "output_tokens"].iter().map(|key| count(usage, key)).sum()
}

/// The outcome a subagent's transcript shows; empty when it cannot be read.
pub fn from_transcript(path: &str) -> Row {
    let mut out = Row::new();
    if path.is_empty() || !fs::metadata(path).is_ok_and(|meta| meta.len() <= MAX_TRANSCRIPT_BYTES) {
        return out;
    }
    let Ok(bytes) = fs::read(path) else { return out };
    // Message ids in the order first seen; a later row of one message replaces its usage.
    let mut turns: Vec<(String, Value)> = Vec::new();
    let mut at: std::collections::HashMap<String, usize> = Default::default();
    let mut tools: HashSet<String> = HashSet::new();
    let (mut first, mut last) = (i64::MAX, i64::MIN);
    let mut model = String::new();
    for line in String::from_utf8_lossy(&bytes).split('\n') {
        if jstext::trim(line).is_empty() {
            continue;
        }
        let Ok(row) = serde_json::from_str::<Value>(line) else { continue };
        if let Some(time) = row.get("timestamp").and_then(Value::as_str).and_then(date_parse) {
            first = first.min(time);
            last = last.max(time);
        }
        if row.get("type").and_then(Value::as_str) != Some("assistant") {
            continue;
        }
        let Some(message) = row.get("message") else { continue };
        if let Some(named) = message.get("model").and_then(Value::as_str).filter(|m| !m.is_empty() && !m.starts_with('<')) {
            model = named.to_string();
        }
        if let Some(usage) = message.get("usage").filter(|u| u.is_object()) {
            let id = jstext::to_json(message.get("id").filter(|v| v.as_str() != Some("")).or_else(|| row.get("uuid")).unwrap_or(&Value::Null));
            match at.get(&id) {
                Some(&index) => turns[index].1 = usage.clone(),
                None => {
                    at.insert(id.clone(), turns.len());
                    turns.push((id, usage.clone()));
                }
            }
        }
        for block in message.get("content").and_then(Value::as_array).into_iter().flatten() {
            if block.get("type").and_then(Value::as_str) == Some("tool_use") {
                tools.insert(jstext::to_json(block.get("id").unwrap_or(&Value::Null)));
            }
        }
    }
    if !model.is_empty() {
        out.insert("resolvedModel".into(), model.into());
    }
    if last >= first {
        out.insert("durationMs".into(), (last - first).into());
    }
    if let Some((_, usage)) = turns.last() {
        out.insert("tokens".into(), whole(usage_total(usage)));
        out.insert("outputTokens".into(), whole(turns.iter().map(|(_, u)| count(u, "output_tokens")).sum()));
    }
    out.insert("toolCalls".into(), tools.len().into());
    out
}

fn stop_outcome(stop: &Value) -> &'static str {
    let status = ["status", "stop_reason", "reason"].iter().find_map(|key| stop.get(*key)?.as_str().filter(|s| !s.is_empty())).unwrap_or("").to_lowercase();
    let errored = stop.get("error").is_some_and(|e| !matches!(e, Value::Null | Value::Bool(false)) && e.as_str() != Some(""));
    if errored || stop.get("success") == Some(&Value::Bool(false)) || FAILED_STATUS.iter().any(|s| status.starts_with(s)) {
        "failed"
    } else {
        "completed"
    }
}

fn truthy(value: Option<&Value>) -> bool {
    !matches!(value, None | Some(Value::Null) | Some(Value::Bool(false))) && value.and_then(Value::as_str) != Some("")
}

/// Appends the finished agent's row to the outcome ledger. The ledger is best-effort.
pub fn append(root: &str, id: &str, roster: &Row, stop: &Value, outcome: &Row, now_ms: i64) {
    let ran = [outcome.get("resolvedModel"), roster.get("resolvedModel"), roster.get("model")];
    let model = ran.into_iter().flatten().filter_map(Value::as_str).find(|m| !m.is_empty()).unwrap_or("");
    let from = |key: &str| outcome.get(key).cloned().unwrap_or(Value::Null);
    let mut row = Row::new();
    row.insert("ts".into(), iso_string(now_ms).into());
    row.insert("id".into(), id.into());
    row.insert("job".into(), roster.get("job").filter(|j| truthy(Some(j))).cloned().unwrap_or_else(|| "".into()));
    row.insert("model".into(), family_of(model).into());
    row.insert("tokens".into(), from("tokens"));
    row.insert("tool_uses".into(), from("toolCalls"));
    row.insert("duration_ms".into(), from("durationMs"));
    row.insert("outcome".into(), stop_outcome(stop).into());
    for (name, key) in [("model_override", "modelOverride"), ("predicted", "difficulty")] {
        if let Some(value) = roster.get(key).filter(|v| truthy(Some(v))) {
            row.insert(name.into(), value.clone());
        }
    }
    if let Some(tickets) = roster.get("tickets").filter(|t| t.as_array().is_some_and(|list| !list.is_empty())) {
        row.insert("tickets".into(), tickets.clone());
    }
    let path = jspath::join(Style::native(), &[root, OUTCOMES_REL]);
    if fs::create_dir_all(jspath::dirname(Style::native(), &path)).is_err() {
        return;
    }
    if let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = file.write_all(format!("{}\n", jstext::to_json(&Value::Object(row))).as_bytes());
    }
}
