//! Where the current turn starts and what the assistant last said, read from the session transcript
//! (hooks/lib/turn-transcript.mjs). A turn starts at the newest user entry that is typed text.

use kit_base::iso_time::date_parse;
use kit_base::jsjson;
use kit_base::jstext;
use kit_store::frameworks::assistant_text::assistant_text_of;
use serde_json::Value;

use crate::js::pattern;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Turn {
    /// The time of the newest typed user entry, 0 when there is none.
    pub turn_start_ms: i64,
    pub last_assistant: Option<String>,
}

/// The string content of a message, else its text blocks joined by newlines.
pub(crate) fn typed_text(content: Option<&Value>) -> String {
    match content {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Array(blocks)) => blocks
            .iter()
            .filter(|b| b.get("type").and_then(Value::as_str) == Some("text"))
            .filter_map(|b| b.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

pub(crate) fn is_tool_result(content: Option<&Value>) -> bool {
    content
        .and_then(Value::as_array)
        .is_some_and(|blocks| blocks.iter().any(|b| b.get("type").and_then(Value::as_str) == Some("tool_result")))
}

/// `entry.type || entry.message.role`.
pub(crate) fn role_of(entry: &Value) -> Option<&str> {
    let named = |v: Option<&Value>| v.and_then(Value::as_str).filter(|s| !s.is_empty()).map(|_| ());
    match named(entry.get("type")) {
        Some(()) => entry.get("type").and_then(Value::as_str),
        None => entry.get("message").and_then(|m| m.get("role")).and_then(Value::as_str),
    }
}

pub(crate) fn content_of(entry: &Value) -> Option<&Value> {
    entry.get("message").and_then(|m| m.get("content"))
}

/// The file's text, read as UTF-8 with replacement as Node reads it.
pub(crate) fn read_text(file: &str) -> Option<String> {
    std::fs::read(file).ok().map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

/// True for a user entry the harness wrote rather than the maintainer.
pub fn is_system_notice(text: &str) -> bool {
    pattern!(r"(?i)^\s*(?:<task-notification\b|<system-reminder\b|\[SYSTEM NOTIFICATION\b|Stop hook feedback:)").is_match(text)
}

/// An unreadable file gives the default.
pub fn parse_transcript(file: &str) -> Turn {
    let Some(text) = read_text(file) else {
        return Turn::default();
    };
    let mut turn = Turn::default();
    for line in text.split('\n').rev().filter(|line| !line.is_empty()) {
        let Ok(entry) = jsjson::parse(line) else {
            continue;
        };
        let role = role_of(&entry);
        let content = content_of(&entry);
        let unsaid = turn.last_assistant.as_deref().is_none_or(str::is_empty);
        if unsaid && role == Some("assistant") {
            turn.last_assistant = Some(assistant_text_of(content.unwrap_or(&Value::Null)));
            continue;
        }
        if turn.turn_start_ms == 0 && role == Some("user") && entry.get("isMeta") != Some(&Value::Bool(true)) && !is_tool_result(content) {
            let typed = typed_text(content);
            if !jstext::trim(&typed).is_empty() && !is_system_notice(&typed) {
                // The harness writes its times with a zone.
                let at = entry.get("timestamp").and_then(Value::as_str);
                turn.turn_start_ms = at.and_then(|at| date_parse(at, 0)).unwrap_or(0);
            }
        }
        if turn.turn_start_ms != 0 && turn.last_assistant.as_deref().is_some_and(|said| !said.is_empty()) {
            break;
        }
    }
    turn
}
