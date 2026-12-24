//! What an agent's context is made of, and how much of it is waste (hooks/lib/context-breakdown.mjs).
//! Sizes are estimates; shares are relative to the transcript's own estimated total.

use std::collections::{HashMap, HashSet};
use std::fs;

use kit_base::jspath::{self, Style};
use kit_base::stat_cache::mtime_ms;
use kit_base::{jstext, Env};
use serde_json::{Map, Value};

use super::{js_string, len16, slice16, string_or_empty, truthy};
use crate::tool_writes::hash_of;

const MAX_TRANSCRIPT_BYTES: u64 = 64 * 1024 * 1024;
const CHARS_PER_TOKEN: u64 = 4;
const TOP_RESULTS: usize = 5;
const SHOWN_SOURCES: usize = 3;
const BULK_MIN_TOKENS: u64 = 2000;
const GARBAGE_MAJORITY: f64 = 0.5;
const PERCENT: f64 = 100.0;
const TOKENS_PER_K: f64 = 1000.0;
const LABEL_CHARS: usize = 48;

pub const BRIEF: &str = "brief";
pub const AGENT: &str = "agent reasoning and text";
pub const WHOLE_READ: &str = "whole-file reads";
pub const PART_READ: &str = "ranged file reads";
pub const RE_READ: &str = "file re-reads";
pub const TEST_LOG: &str = "build/test logs";
pub const BROKER: &str = "broker output";
pub const Q: &str = "q results";
pub const SEARCH: &str = "search results";
pub const DUMP: &str = "bash dumps";
pub const OTHER: &str = "other tool results";
pub const REPEAT: &str = "repeated task output";

const GARBAGE: [&str; 4] = [TEST_LOG, BROKER, DUMP, RE_READ];
const FIX: [(&str, &str); 5] = [
    (REPEAT, "the same line repeated (Compiling walls, queued/running ticks): read result-summary.mjs <job>, never the raw log or a polled wait"),
    (TEST_LOG, "read the failing test lines, not the whole log (run the one test by name; filter the log)"),
    (BROKER, "print only the verdict line of broker output"),
    (DUMP, "filter a command (head, a pattern) before its output reaches the context"),
    (RE_READ, "read each file once; keep line ranges or the code graph for the second look"),
];

/// `collapseRepeats(lines)` of scripts/broker/collapse-repeats.mjs, which lives above this crate.
pub type Collapse<'a> = &'a dyn Fn(&[&str]) -> Vec<String>;

#[derive(Clone, Debug, PartialEq)]
pub struct TopResult {
    pub label: String,
    pub tokens: u64,
    pub repeated: u64,
    pub source: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Avoidable {
    pub label: String,
    pub tokens: u64,
    pub source: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Breakdown {
    pub total: u64,
    /// `(source, tokens)` in the order each source first appeared.
    pub shares: Vec<(String, u64)>,
    pub top: Vec<TopResult>,
    pub garbage: f64,
    pub avoidable: Vec<Avoidable>,
    pub avoidable_tokens: u64,
    pub hints: Vec<String>,
}

fn test_patterns() -> &'static [regex::Regex; 3] {
    static PATTERNS: std::sync::LazyLock<[regex::Regex; 3]> = std::sync::LazyLock::new(|| {
        [
            r"(?-u:\b)(submit|wait|watch)\.mjs(?-u:\b)|(?-u:\b)broker(?-u:\b)",
            r"(?-u:\b)q\.mjs(?-u:\b)|(?-u:\b)code-graph(?-u:\b)",
            r"(?-u:\b)cargo(?-u:\b)|(?-u:\b)npm(?-u:\b)|node --test|\.test\.mjs|(?-u:\b)pytest(?-u:\b)|(?-u:\b)go test(?-u:\b)|(?-u:\b)make(?-u:\b)|(?-u:\b)tsc(?-u:\b)|(?-u:\b)node hooks/[^\t\n\x0B\x0C\r ]*test",
        ]
        .map(|p| regex::Regex::new(p).expect("fixed pattern"))
    });
    &PATTERNS
}

fn tokens_of(text: &str) -> u64 {
    (len16(text) as u64).div_ceil(CHARS_PER_TOKEN)
}

fn blocks_of(content: Option<&Value>) -> Vec<Value> {
    match content {
        Some(Value::Array(items)) => items.clone(),
        other => {
            let text = other.filter(|v| !v.is_null()).map(js_string).unwrap_or_default();
            vec![serde_json::json!({ "type": "text", "text": text })]
        }
    }
}

fn kind(block: &Value) -> Option<&str> {
    block.get("type").and_then(Value::as_str)
}

/// The first of `block.text`, `block.thinking` that is neither missing nor null, as `String` prints it.
fn said(block: &Value, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|k| block.get(*k).filter(|v| !v.is_null())).map(js_string)
}

fn text_of(content: Option<&Value>) -> String {
    let part = |b: &Value| match b {
        Value::String(s) => s.clone(),
        _ => said(b, &["text"]).unwrap_or_else(|| if kind(b) == Some("image") { String::new() } else { jstext::to_json(b) }),
    };
    blocks_of(content).iter().map(part).collect::<Vec<_>>().join("\n")
}

fn clip(text: &str) -> String {
    if len16(text) > LABEL_CHARS {
        format!("{}...", slice16(text, 0, LABEL_CHARS))
    } else {
        text.to_string()
    }
}

fn bash_source(command: &str) -> &'static str {
    let [broker, q, test] = test_patterns();
    if broker.is_match(command) {
        BROKER
    } else if q.is_match(command) {
        Q
    } else if test.is_match(command) {
        TEST_LOG
    } else {
        DUMP
    }
}

/// The source and short label of the result a tool call produced; `seen` holds the paths already read.
fn classify(call: Option<&Value>, seen: &mut HashSet<String>) -> (&'static str, String) {
    let input = call.and_then(|c| c.get("input"));
    let field = |k: &str| input.and_then(|i| i.get(k));
    let name = string_or_empty(call.and_then(|c| c.get("name")));
    match name.as_str() {
        "Read" => {
            let path = string_or_empty(field("file_path"));
            let again = !seen.insert(path.clone());
            let part = field("offset").is_some() || field("limit").is_some();
            let source = if again { RE_READ } else if part { PART_READ } else { WHOLE_READ };
            (source, format!("Read {}", clip(&path)))
        }
        "Bash" => {
            let command = string_or_empty(field("command"));
            (bash_source(&command), format!("Bash {}", clip(&command)))
        }
        "Grep" | "Glob" => (SEARCH, format!("{name} {}", clip(&string_or_empty(field("pattern"))))),
        _ => (OTHER, if name.is_empty() { "tool".to_string() } else { name }),
    }
}

fn parse(path: &str) -> Option<Vec<Value>> {
    if fs::metadata(path).ok()?.len() > MAX_TRANSCRIPT_BYTES {
        return Some(Vec::new());
    }
    let bytes = fs::read(path).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    Some(text.split('\n').filter(|l| !jstext::trim(l).is_empty()).filter_map(|l| serde_json::from_str(l).ok()).collect())
}

/// Bulk output, and the repeated lines inside any result, are the avoidable tokens.
fn avoidable_of(results: &[TopResult]) -> Vec<Avoidable> {
    let bulk = results
        .iter()
        .filter(|r| GARBAGE.contains(&r.source.as_str()) && r.tokens.saturating_sub(r.repeated) >= BULK_MIN_TOKENS)
        .map(|r| Avoidable { label: r.label.clone(), tokens: r.tokens - r.repeated, source: r.source.clone() });
    let repeats = results
        .iter()
        .filter(|r| r.repeated > 0)
        .map(|r| Avoidable { label: format!("repeated lines of {}", r.label), tokens: r.repeated, source: REPEAT.to_string() });
    let mut all: Vec<Avoidable> = bulk.chain(repeats).collect();
    all.sort_by_key(|a| std::cmp::Reverse(a.tokens));
    all
}

fn add(shares: &mut Vec<(String, u64)>, source: &str, tokens: u64) {
    match shares.iter_mut().find(|(s, _)| s == source) {
        Some(share) => share.1 += tokens,
        None => shares.push((source.to_string(), tokens)),
    }
}

/// The composition of a transcript JSONL, None when it is unreadable or empty.
pub fn context_breakdown(path: &str, collapse: Collapse) -> Option<Breakdown> {
    let mut shares = Vec::new();
    let mut results: Vec<TopResult> = Vec::new();
    let mut calls: HashMap<String, Value> = HashMap::new();
    let mut seen = HashSet::new();
    for row in parse(path)? {
        // A JSON `null` line carries no message.
        let Some(msg) = row.get("message").filter(|m| truthy(Some(m))) else { continue };
        let assistant = kind(&row) == Some("assistant");
        for block in blocks_of(msg.get("content")) {
            if block.is_null() {
                return None;
            }
            if assistant {
                if kind(&block) == Some("tool_use") {
                    let input = block.get("input").filter(|v| !v.is_null()).map(jstext::to_json).unwrap_or_else(|| "{}".to_string());
                    add(&mut shares, AGENT, tokens_of(&input));
                    calls.insert(block.get("id").map(js_string).unwrap_or_default(), block);
                } else {
                    add(&mut shares, AGENT, tokens_of(&said(&block, &["text", "thinking"]).unwrap_or_default()));
                }
            } else if kind(&block) == Some("tool_result") {
                let id = block.get("tool_use_id").map(js_string).unwrap_or_default();
                let (source, label) = classify(calls.get(&id), &mut seen);
                let text = text_of(block.get("content"));
                let tokens = tokens_of(&text);
                let lines: Vec<&str> = text.split('\n').collect();
                let repeated = tokens.saturating_sub(tokens_of(&collapse(&lines).join("\n")));
                add(&mut shares, source, tokens - repeated);
                add(&mut shares, REPEAT, repeated);
                results.push(TopResult { label, tokens, repeated, source: source.to_string() });
            } else {
                let text = match &block {
                    Value::String(s) => s.clone(),
                    _ => said(&block, &["text"]).unwrap_or_default(),
                };
                add(&mut shares, BRIEF, tokens_of(&text));
            }
        }
    }
    let total: u64 = shares.iter().map(|(_, t)| t).sum();
    if total == 0 {
        return None;
    }
    let mut avoidable = avoidable_of(&results);
    let avoidable_tokens: u64 = avoidable.iter().map(|r| r.tokens).sum();
    let mut hints: Vec<String> = Vec::new();
    for found in &avoidable {
        if let Some((_, fix)) = FIX.iter().find(|(source, _)| *source == found.source) {
            if !hints.iter().any(|h| h == fix) {
                hints.push(fix.to_string());
            }
        }
    }
    let mut top = results;
    top.sort_by_key(|r| std::cmp::Reverse(r.tokens));
    top.truncate(TOP_RESULTS);
    avoidable.truncate(TOP_RESULTS);
    Some(Breakdown { total, shares, top, garbage: avoidable_tokens as f64 / total as f64, avoidable, avoidable_tokens, hints })
}

fn object<const N: usize>(pairs: [(&str, Value); N]) -> Value {
    Value::Object(pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

impl Breakdown {
    /// The JSON object the JavaScript caches, keys in its order.
    pub fn to_value(&self) -> Value {
        let shares: Map<String, Value> = self.shares.iter().map(|(s, t)| (s.clone(), Value::from(*t))).collect();
        let top = self.top.iter().map(|r| {
            object([("label", r.label.as_str().into()), ("tokens", r.tokens.into()), ("repeated", r.repeated.into()), ("source", r.source.as_str().into())])
        });
        let avoidable = self
            .avoidable
            .iter()
            .map(|r| object([("label", r.label.as_str().into()), ("tokens", r.tokens.into()), ("source", r.source.as_str().into())]));
        object([
            ("total", self.total.into()),
            ("shares", Value::Object(shares)),
            ("top", top.collect::<Vec<_>>().into()),
            ("garbage", self.garbage.into()),
            ("avoidable", avoidable.collect::<Vec<_>>().into()),
            ("avoidableTokens", self.avoidable_tokens.into()),
            ("hints", self.hints.clone().into()),
        ])
    }

    /// None for a cached `null` or a value of another shape.
    pub fn from_value(value: &Value) -> Option<Breakdown> {
        let number = |v: &Value, k: &str| v.get(k).and_then(Value::as_f64).map(|n| n as u64);
        let text = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).map(str::to_string);
        let top = value.get("top")?.as_array()?.iter().map(|r| {
            Some(TopResult { label: text(r, "label")?, tokens: number(r, "tokens")?, repeated: number(r, "repeated")?, source: text(r, "source")? })
        });
        let avoidable = value.get("avoidable")?.as_array()?.iter().map(|r| Some(Avoidable { label: text(r, "label")?, tokens: number(r, "tokens")?, source: text(r, "source")? }));
        Some(Breakdown {
            total: number(value, "total")?,
            shares: value.get("shares")?.as_object()?.iter().map(|(k, v)| (k.clone(), v.as_f64().unwrap_or(0.0) as u64)).collect(),
            top: top.collect::<Option<_>>()?,
            garbage: value.get("garbage")?.as_f64()?,
            avoidable: avoidable.collect::<Option<_>>()?,
            avoidable_tokens: number(value, "avoidableTokens")?,
            hints: value.get("hints")?.as_array()?.iter().filter_map(|h| h.as_str().map(str::to_string)).collect(),
        })
    }
}

fn cache_dir(env: &Env) -> String {
    let base = env.non_empty("CLAUDE_KIT_TURN_STATE").map(str::to_string).unwrap_or_else(|| env.temp_dir());
    jspath::join(Style::native(), &[&base, "claude-kit-waste"])
}

/// [`context_breakdown`] cached on disk by the transcript's path, size and mtime.
pub fn waste_of(path: &str, env: &Env, collapse: Collapse) -> Option<Breakdown> {
    if path.is_empty() {
        return None;
    }
    let dir = cache_dir(env);
    let entry = fs::metadata(path).ok().map(|meta| {
        let key = format!("{}:{}", meta.len(), jstext::number_text(mtime_ms(&meta)));
        (key, jspath::join(Style::native(), &[&dir, &format!("{}.json", hash_of(path.as_bytes()))]))
    });
    if let Some((key, file)) = &entry {
        let cached: Option<Value> = fs::read(file).ok().and_then(|b| serde_json::from_slice(&b).ok());
        if let Some(hit) = cached.filter(|c| c.get("key").and_then(Value::as_str) == Some(key)) {
            return hit.get("result").and_then(Breakdown::from_value);
        }
    }
    let result = context_breakdown(path, collapse);
    if let Some((key, file)) = entry {
        let value = object([("key", key.into()), ("result", result.as_ref().map(Breakdown::to_value).unwrap_or(Value::Null))]);
        // The cache is best effort.
        let _ = fs::create_dir_all(&dir).and_then(|()| fs::write(file, jstext::to_json(&value)));
    }
    result
}

fn thousands(n: f64) -> String {
    format!("{}k", jstext::number_text((n / TOKENS_PER_K + 0.5).floor()))
}

fn percent(part: f64, whole: f64) -> String {
    format!("{}%", jstext::number_text((part / whole * PERCENT + 0.5).floor()))
}

/// The one-line composition report, empty when the transcript is unreadable.
pub fn breakdown_line(path: &str, context_tokens: Option<f64>, id: &str, env: &Env, collapse: Collapse) -> String {
    let Some(b) = waste_of(path, env, collapse) else {
        return String::new();
    };
    let total = b.total as f64;
    let mut by_size = b.shares.clone();
    by_size.sort_by_key(|(_, t)| std::cmp::Reverse(*t));
    let sources: Vec<String> = by_size.iter().take(SHOWN_SOURCES).map(|(name, t)| format!("{} {name}", percent(*t as f64, total))).collect();
    let top: Vec<String> = b.top.iter().map(|r| format!("{} {}", r.label, thousands(r.tokens as f64))).collect();
    let verdict = if b.garbage > GARBAGE_MAJORITY {
        format!(" MOSTLY GARBAGE INPUT ({} bulk tool output); fix: {}", percent(b.garbage, 1.0), b.hints.join("; "))
    } else {
        b.hints.first().map(|hint| format!(" avoidable: {hint}")).unwrap_or_default()
    };
    let at = thousands(context_tokens.unwrap_or(total));
    format!("agent {id} at {at}: {}; top: {}.{verdict}", sources.join(", "), top.join("; "))
}
