//! Where the current turn starts and what the assistant last said (hooks/lib/turn-transcript.mjs). A turn starts at the
//! newest user entry that is typed text.

use kit_base::jstext;
pub use kit_store::dispatch::turn_text::is_system_notice;
use kit_store::transcript::{said, Digest, Entry};
use serde_json::Value;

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

pub fn turn_start_of(digest: &Digest) -> Turn {
    let mut turn = Turn::default();
    for entry in digest.entries.iter().rev() {
        let unsaid = turn.last_assistant.as_deref().is_none_or(str::is_empty);
        match entry {
            Entry::Assistant { items, .. } if unsaid => {
                turn.last_assistant = Some(said(items));
                continue;
            }
            Entry::User(user) if turn.turn_start_ms == 0 && !user.meta && !user.tool_result => {
                if !jstext::trim(&user.text).is_empty() && !is_system_notice(&user.text) {
                    turn.turn_start_ms = user.at_ms.unwrap_or(0);
                }
            }
            _ => {}
        }
        if turn.turn_start_ms != 0 && turn.last_assistant.as_deref().is_some_and(|said| !said.is_empty()) {
            break;
        }
    }
    if turn.last_assistant.as_deref().is_none_or(str::is_empty) {
        turn.last_assistant = digest.earlier_reply.clone().or(turn.last_assistant);
    }
    turn
}

/// An unreadable file gives the default.
pub fn parse_transcript(file: &str) -> Turn {
    read_text(file).map(|text| turn_start_of(&Digest::whole(&text))).unwrap_or_default()
}
