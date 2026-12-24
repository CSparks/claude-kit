//! What a delegation cost (hooks/agent-outcome.mjs): the outcome fields of a roster row. An outcome holds only the
//! fields its source carries, in the JavaScript's key order. Nothing here fails.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};

use kit_base::{jsjson, jstext};
use serde_json::{Map, Value};

use crate::js::date_parse;
use crate::tickets::gate_tokens::JOB;

const MAX_TRANSCRIPT_BYTES: u64 = 64 * 1024 * 1024;
const TAIL_BYTES: u64 = 256 * 1024;

/// The `[job: <name>]` token a dispatcher put in the brief, lower-cased, or empty.
pub fn declared_job(prompt: &str) -> String {
    let found = JOB.regex().and_then(|pattern| pattern.captures(prompt));
    found.and_then(|c| c.get(1)).map_or_else(String::new, |job| job.as_str().to_lowercase())
}

fn number(x: f64) -> Value {
    if x.fract() == 0.0 && x.abs() < 9e15 {
        Value::from(x as i64)
    } else {
        Value::from(x)
    }
}

fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

pub fn outcome_from_response(response: &Value) -> Map<String, Value> {
    let mut out = Map::new();
    if let Some(model) = response.get("resolvedModel").and_then(Value::as_str).filter(|m| !m.is_empty()) {
        out.insert("resolvedModel".into(), model.into());
    }
    for (from, to) in [("totalDurationMs", "durationMs"), ("totalTokens", "tokens"), ("totalToolUseCount", "toolCalls")] {
        if let Some(value) = response.get(from).filter(|v| v.is_number()) {
            out.insert(to.into(), value.clone());
        }
    }
    out
}

fn count(usage: &Value, key: &str) -> f64 {
    usage.get(key).and_then(Value::as_f64).unwrap_or(0.0)
}

/// The final request's total: input, cache and output tokens.
pub fn usage_total(usage: &Value) -> f64 {
    ["input_tokens", "cache_creation_input_tokens", "cache_read_input_tokens", "output_tokens"].iter().map(|key| count(usage, key)).sum()
}

/// The outcome of a subagent from its transcript JSONL; empty when unreadable or too large.
pub fn outcome_from_transcript(path: &str) -> Map<String, Value> {
    let small = !path.is_empty() && std::fs::metadata(path).is_ok_and(|m| m.len() <= MAX_TRANSCRIPT_BYTES);
    let Some(bytes) = small.then(|| std::fs::read(path).ok()).flatten() else { return Map::new() };
    // The last usage is that of the last message first seen: a repeated id keeps its place.
    let mut turns: Vec<(String, Value)> = Vec::new();
    let mut turn_at = std::collections::HashMap::new();
    let mut tool_ids = std::collections::HashSet::new();
    let mut span: Option<(i64, i64)> = None;
    let mut model = String::new();
    for line in String::from_utf8_lossy(&bytes).split('\n') {
        if jstext::trim(line).is_empty() {
            continue;
        }
        let Ok(row) = jsjson::parse(line) else { continue };
        if let Some(at) = row.get("timestamp").and_then(Value::as_str).and_then(|t| date_parse(t, 0)) {
            span = Some(span.map_or((at, at), |(first, last)| (first.min(at), last.max(at))));
        }
        let assistant = row.get("type").and_then(Value::as_str) == Some("assistant");
        let Some(message) = row.get("message").filter(|m| assistant && truthy(m)) else { continue };
        if let Some(name) = message.get("model").and_then(Value::as_str).filter(|m| !m.is_empty() && !m.starts_with('<')) {
            model = name.to_string();
        }
        if let Some(usage) = message.get("usage").filter(|u| truthy(u)) {
            let id = message.get("id").filter(|v| truthy(v)).or_else(|| row.get("uuid"));
            let key = id.map(Value::to_string).unwrap_or_default();
            match turn_at.get(&key) {
                Some(&at) => turns[at] = (key, usage.clone()),
                None => {
                    turn_at.insert(key.clone(), turns.len());
                    turns.push((key, usage.clone()));
                }
            }
        }
        for block in message.get("content").and_then(Value::as_array).into_iter().flatten() {
            if block.get("type").and_then(Value::as_str) == Some("tool_use") {
                tool_ids.insert(block.get("id").map(Value::to_string));
            }
        }
    }
    let mut out = Map::new();
    if !model.is_empty() {
        out.insert("resolvedModel".into(), model.into());
    }
    if let Some((first, last)) = span {
        out.insert("durationMs".into(), number((last - first) as f64));
    }
    if let Some((_, usage)) = turns.last() {
        out.insert("tokens".into(), number(usage_total(usage)));
        out.insert("outputTokens".into(), number(turns.iter().map(|(_, u)| count(u, "output_tokens")).sum()));
    }
    out.insert("toolCalls".into(), tool_ids.len().into());
    out
}

fn tail(path: &str) -> Option<Vec<u8>> {
    let mut file = File::open(path).ok()?;
    let size = file.metadata().ok()?.len();
    let length = size.min(TAIL_BYTES);
    file.seek(SeekFrom::Start(size - length)).ok()?;
    let mut bytes = Vec::new();
    file.take(length).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

/// The context size of a running agent: the last request's total in its transcript's tail.
pub fn last_context_tokens(path: &str) -> Option<f64> {
    let bytes = tail(path)?;
    // A cut first line or a line that is not JSON is passed over.
    String::from_utf8_lossy(&bytes).split('\n').rev().find_map(|line| {
        let row = jsjson::parse(line).ok()?;
        row.get("message")?.get("usage").filter(|u| truthy(u)).map(usage_total)
    })
}
