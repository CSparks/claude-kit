//! The newest maintainer message and the assistant text after it, read from a transcript file (hooks/lib/turn-text.mjs).

use std::collections::HashSet;
use std::sync::LazyLock;

use kit_base::jstext;
use regex::Regex;
use serde_json::{json, Value};

use super::harness_frames::harness_frame;
use super::JS_SPACE;

static COMPACT: LazyLock<Regex> = LazyLock::new(|| {
    let pattern = format!(r"^[{JS_SPACE}]*This session is being continued from a previous conversation that ran out of context(?-u:\b)");
    Regex::new(&pattern).expect("fixed pattern")
});
static HOOK_DENIAL: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!(r"^[{JS_SPACE}]*PreToolUse:[^{JS_SPACE}]+ hook error")).expect("fixed pattern"));

/// One block of assistant prose.
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    /// "text" or "narration".
    pub kind: String,
    pub text: String,
    /// Written after the newest Stop-hook run, so no Stop gate has read it yet.
    pub after_stop: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TurnText {
    pub last_user: String,
    pub prose: String,
    pub newest_prose: String,
    pub blocks: Vec<Block>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TurnCall {
    pub id: Value,
    pub name: String,
    pub input: Value,
    pub denied: bool,
}

/// The text of a string content, or its text blocks joined by newlines.
fn text_of(content: Option<&Value>) -> String {
    match content {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(blocks)) => blocks
            .iter()
            .filter(|b| is_type(b, "text"))
            .filter_map(|b| b.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

fn is_type(value: &Value, wanted: &str) -> bool {
    value.get("type").and_then(Value::as_str) == Some(wanted)
}

fn content(entry: &Value) -> Option<&Value> {
    entry.get("message").and_then(|m| m.get("content"))
}

fn is_tool_result(content: Option<&Value>) -> bool {
    content.and_then(Value::as_array).is_some_and(|blocks| blocks.iter().any(|b| is_type(b, "tool_result")))
}

pub fn harness_text(text: &str) -> bool {
    harness_frame(text) || COMPACT.is_match(text)
}

fn is_harness(entry: &Value, text: &str) -> bool {
    let set = |key: &str| entry.get(key) == Some(&Value::Bool(true));
    set("isMeta") || set("isCompactSummary") || harness_text(text)
}

/// The blocks of `entry` of one `kind`, only when the entry itself is of `entry_type`.
fn blocks_of_kind<'a>(entry: &'a Value, entry_type: &str, kind: &'a str) -> impl Iterator<Item = &'a Value> {
    let blocks = if is_type(entry, entry_type) { content(entry).and_then(Value::as_array) } else { None };
    blocks.into_iter().flatten().filter(move |b| is_type(b, kind))
}

fn tool_uses(entry: &Value) -> impl Iterator<Item = &Value> {
    blocks_of_kind(entry, "assistant", "tool_use")
}

fn read_lines(file: &str) -> Option<Vec<String>> {
    let bytes = std::fs::read(file).ok()?;
    Some(String::from_utf8_lossy(&bytes).split('\n').filter(|l| !l.is_empty()).map(str::to_string).collect())
}

fn parsed(line: &str) -> Option<Value> {
    serde_json::from_str(line).ok()
}

/// The lines before the entry holding the call, with that entry's blocks above the call appended as one more entry.
fn lines_before_call(mut lines: Vec<String>, id: &str, adjacent: bool) -> Option<Vec<String>> {
    let is_call = |b: &Value| b.get("id").and_then(Value::as_str) == Some(id);
    let at = lines.iter().position(|l| l.contains(id) && parsed(l).is_some_and(|e| tool_uses(&e).any(is_call)))?;
    let own = if adjacent { parsed(&lines[at]).as_ref().and_then(content).and_then(Value::as_array).cloned() } else { None };
    lines.truncate(at);
    if let Some(own) = own {
        if let Some(upto) = own.iter().position(|b| is_type(b, "tool_use") && is_call(b)).filter(|n| *n > 0) {
            lines.push(jstext::to_json(&json!({ "type": "assistant", "message": { "content": own[..upto] } })));
        }
    }
    Some(lines)
}

/// The turn as read from `file`; with `before_tool_use_id` only what precedes that call, and with `adjacent` only the
/// prose directly above it. None when the file is unreadable or the call is not in it.
pub fn turn_text(file: &str, before_tool_use_id: Option<&str>, adjacent: bool) -> Option<TurnText> {
    todo!()
}

/// The calls of the tools named, made in the current turn, oldest first.
pub fn turn_calls(file: &str, tool_names: &HashSet<&str>) -> Vec<TurnCall> {
    let Some(lines) = read_lines(file) else {
        return Vec::new();
    };
    let entries: Vec<Option<Value>> = lines.iter().map(|l| parsed(l)).collect();
    let denied: HashSet<String> = entries
        .iter()
        .flatten()
        .flat_map(|e| blocks_of_kind(e, "user", "tool_result"))
        .filter(|b| HOOK_DENIAL.is_match(&text_of(b.get("content"))))
        .filter_map(|b| b.get("tool_use_id").map(jstext::to_json))
        .collect();
    let mut turn: Vec<Vec<TurnCall>> = Vec::new();
    for entry in entries.iter().rev().flatten() {
        if is_type(entry, "user") && !is_tool_result(content(entry)) {
            let text = text_of(content(entry));
            let text = jstext::trim(&text);
            if !text.is_empty() && !is_harness(entry, text) {
                break;
            }
        }
        let calls = tool_uses(entry).filter_map(|b| {
            let name = b.get("name")?.as_str().filter(|n| tool_names.contains(n))?;
            let id = b.get("id").cloned().unwrap_or(Value::Null);
            let denied = denied.contains(&jstext::to_json(&id));
            Some(TurnCall { name: name.to_string(), input: b.get("input").cloned().unwrap_or(Value::Null), denied, id })
        });
        turn.push(calls.collect());
    }
    turn.into_iter().rev().flatten().collect()
}
