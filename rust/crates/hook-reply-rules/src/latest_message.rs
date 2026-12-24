//! The maintainer's newest message in a transcript, mid-turn ones included (hooks/lib/latest-message.mjs): one sent
//! while a turn runs is a `queued_command` attachment, not a user entry.

use kit_base::{jsjson, jstext};
use kit_store::dispatch::turn_text::harness_text;
use serde_json::Value;

use crate::turn_transcript::{content_of, is_tool_result, read_text, role_of};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Latest {
    pub text: String,
    /// A turn has ended since it: a closing reply already went out.
    pub answered: bool,
}

fn block_text(content: Option<&Value>) -> String {
    match content {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Array(blocks)) => blocks
            .iter()
            .filter(|b| b.get("type").and_then(Value::as_str) == Some("text"))
            .map(|b| b.get("text").and_then(Value::as_str).unwrap_or(""))
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

fn message_of(entry: &Value) -> String {
    let kind = entry.get("type").and_then(Value::as_str);
    let queued = entry.get("attachment").filter(|a| a.get("type").and_then(Value::as_str) == Some("queued_command"));
    if let (Some("attachment"), Some(attachment)) = (kind, queued) {
        return attachment.get("prompt").and_then(Value::as_str).unwrap_or("").to_string();
    }
    let flagged = |key: &str| entry.get(key) == Some(&Value::Bool(true));
    let content = content_of(entry);
    if role_of(entry) != Some("user") || flagged("isMeta") || flagged("isCompactSummary") || is_tool_result(content) {
        return String::new();
    }
    block_text(content)
}

/// `None` when the file is unreadable or holds no message of his.
pub fn latest_message(file: &str) -> Option<Latest> {
    let text = read_text(file)?;
    let mut answered = false;
    for line in text.split('\n').rev() {
        let Ok(entry) = jsjson::parse(line) else {
            continue;
        };
        if entry.get("type").and_then(Value::as_str) == Some("system") && entry.get("subtype").and_then(Value::as_str) == Some("turn_duration") {
            answered = true;
            continue;
        }
        let message = message_of(&entry);
        let message = jstext::trim(&message);
        if !message.is_empty() && !harness_text(message) {
            return Some(Latest { text: message.to_string(), answered });
        }
    }
    None
}
