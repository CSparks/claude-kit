//! What an agent's context is made of, and how much of it is waste (hooks/lib/context-breakdown.mjs).
//! Sizes are estimates; shares are relative to the transcript's own estimated total.

use std::collections::{HashMap, HashSet};
use std::fs;

use kit_base::jstext;
use serde_json::Value;

use super::{js_string, len16, slice16, string_or_empty, truthy};

const MAX_TRANSCRIPT_BYTES: u64 = 64 * 1024 * 1024;
const CHARS_PER_TOKEN: u64 = 4;
const TOP_RESULTS: usize = 5;
const BULK_MIN_TOKENS: u64 = 2000;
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

pub use super::waste_cache::{breakdown_line, waste_of};
