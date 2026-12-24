//! The newest maintainer message and the assistant text after it, read from a transcript file (hooks/lib/turn-text.mjs).

use std::collections::HashSet;
use std::sync::LazyLock;

use kit_base::jstext;
use regex::Regex;
use serde_json::{json, Value};

use super::harness_frames::harness_frame;
use super::{string_or_empty, JS_SPACE};
use crate::frameworks::assistant_text::{assistant_blocks_of, Kind};

const STOP_SUMMARY: &str = "stop_hook_summary";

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
    let mut lines = read_lines(file)?;
    if let Some(id) = before_tool_use_id.filter(|id| !id.is_empty()) {
        lines = lines_before_call(lines, id, adjacent)?;
    }
    // Entries are read newest first, so each entry's blocks are collected as a group and turned round at the end.
    let mut groups: Vec<Vec<Block>> = Vec::new();
    let mut last_user = String::new();
    let (mut stop_seen, mut cut) = (false, false);
    for entry in lines.iter().rev().filter_map(|l| parsed(l)) {
        stop_seen |= entry.get("subtype").and_then(Value::as_str) == Some(STOP_SUMMARY);
        let role = string_or_empty(entry.get("type"));
        let role = if role.is_empty() { string_or_empty(entry.get("message").and_then(|m| m.get("role"))) } else { role };
        if role == "assistant" {
            let separates = adjacent && tool_uses(&entry).next().is_some();
            if !(adjacent && cut) {
                let content = content(&entry).map(|c| if separates { after_last_tool_use(c) } else { c.clone() });
                let blocks = content.map(|c| assistant_blocks_of(&c)).unwrap_or_default();
                let group = blocks.into_iter().filter_map(|b| {
                    let text = jstext::trim(&b.text).to_string();
                    let kind = match b.kind {
                        Kind::Text => "text",
                        Kind::Narration => "narration",
                    };
                    (!text.is_empty()).then(|| Block { kind: kind.to_string(), text, after_stop: !stop_seen })
                });
                groups.push(group.collect());
            }
            cut |= separates;
        } else if role == "user" {
            let text = text_of(content(&entry));
            let text = jstext::trim(&text);
            if is_tool_result(content(&entry)) {
                cut = true;
            } else if !text.is_empty() && !is_harness(&entry, text) {
                last_user = text.to_string();
                break;
            }
        }
    }
    let blocks: Vec<Block> = groups.into_iter().rev().flatten().collect();
    let prose = blocks.iter().map(|b| b.text.as_str()).collect::<Vec<_>>().join("\n\n");
    let newest_prose = blocks.last().map(|b| b.text.clone()).unwrap_or_default();
    Some(TurnText { last_user, prose, newest_prose, blocks })
}

/// The blocks of an assistant entry that come after its last tool call.
fn after_last_tool_use(content: &Value) -> Value {
    let Some(blocks) = content.as_array() else {
        return content.clone();
    };
    let start = blocks.iter().rposition(|b| is_type(b, "tool_use")).map_or(0, |last| last + 1);
    Value::Array(blocks[start..].to_vec())
}

/// The calls of the tools named, made in the current turn, oldest first. None when the file cannot be read, which is
/// not the same as a turn with no such call.
pub fn turn_calls(file: &str, tool_names: &HashSet<&str>) -> Option<Vec<TurnCall>> {
    let lines = read_lines(file)?;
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
    Some(turn.into_iter().rev().flatten().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn transcript(name: &str, rows: &[Value]) -> String {
        let path = std::env::temp_dir().join(format!("kit-turn-{name}-{}.jsonl", std::process::id()));
        let body: Vec<String> = rows.iter().map(jstext::to_json).collect();
        std::fs::write(&path, body.join("\n")).expect("fixture file");
        path.to_string_lossy().into_owned()
    }

    fn assistant(content: Value) -> Value {
        json!({ "type": "assistant", "message": { "content": content } })
    }

    fn user(content: Value) -> Value {
        json!({ "type": "user", "message": { "content": content } })
    }

    #[test]
    fn the_turn_starts_at_the_newest_typed_message() {
        let file = transcript(
            "basic",
            &[
                user(json!("earlier")),
                assistant(json!("old prose")),
                user(json!("do it")),
                assistant(json!([{ "type": "text", "text": "first" }])),
                json!({ "subtype": "stop_hook_summary" }),
                user(json!("<system-reminder>x</system-reminder>")),
                assistant(json!([{ "type": "text", "text": "above" }, { "type": "tool_use", "id": "t1", "name": "Ask", "input": {} }])),
                user(json!([{ "type": "tool_result", "tool_use_id": "t1", "content": "PreToolUse:Ask hook error: no" }])),
                assistant(json!("after")),
            ],
        );
        let turn = turn_text(&file, None, false).expect("readable");
        assert_eq!(turn.last_user, "do it");
        assert_eq!(turn.prose, "first\n\nabove\n\nafter");
        assert_eq!(turn.newest_prose, "after");
        assert_eq!(turn.blocks.iter().map(|b| b.after_stop).collect::<Vec<_>>(), [false, true, true]);
        let adjacent = turn_text(&file, Some("t1"), true).expect("call found");
        assert_eq!(adjacent.prose, "first\n\nabove");
        assert_eq!(turn_text(&file, Some("none"), false), None);
        let calls = turn_calls(&file, &HashSet::from(["Ask"])).expect("readable");
        assert_eq!(calls.iter().map(|c| (c.name.as_str(), c.denied)).collect::<Vec<_>>(), [("Ask", true)]);
        let _ = std::fs::remove_file(file);
    }

    #[test]
    fn an_unreadable_transcript_is_not_an_empty_turn() {
        assert_eq!(turn_calls("/no/such/transcript", &HashSet::new()), None);
        assert_eq!(turn_text("/no/such/transcript", None, false), None);
    }
}
