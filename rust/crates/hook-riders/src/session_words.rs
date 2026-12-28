//! What people wrote to a session: the maintainer's messages and those another session sent, out of a prompt or the
//! transcript. Reports of agents, notices and hook text are neither.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};

use hook_reply_rules::asked_scan::human_messages;
use kit_store::dispatch::harness_frames::own_words;
use kit_store::dispatch::turn_text::harness_text;
use regex::Regex;
use serde_json::{json, Value};
use std::sync::LazyLock;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    pub text: String,
    /// Another session wrote it.
    pub peer: bool,
}

/// The bodies of the messages of other sessions in a text, each frame at the start of a line.
fn peer_bodies(text: &str) -> Vec<String> {
    static FRAME: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?is)(?:^|\n)[ \t]*<cross-session-message\b[^>]*>(.*?)(?:</cross-session-message>|$)").expect("fixed pattern")
    });
    FRAME.captures_iter(text).map(|c| c[1].trim().to_string()).filter(|body| !body.is_empty()).collect()
}

/// What a prompt says, and whether another session said it.
pub fn of_prompt(prompt: &str) -> Option<Message> {
    let bodies = peer_bodies(prompt);
    if !bodies.is_empty() {
        return Some(Message { text: bodies.join("\n"), peer: true });
    }
    let text = own_words(prompt);
    (!text.is_empty() && !harness_text(&text)).then_some(Message { text, peer: false })
}

fn of_entry(entry: &Value) -> Option<Message> {
    let queued = entry.pointer("/attachment/prompt").and_then(Value::as_str);
    let sent = entry.pointer("/message/content").and_then(Value::as_str);
    let bodies = queued.or(sent).map(peer_bodies).unwrap_or_default();
    if !bodies.is_empty() {
        return Some(Message { text: bodies.join("\n"), peer: true });
    }
    // Older entries name no writer of a queued message.
    let named;
    let entry = if queued.is_some() && entry.pointer("/attachment/origin").is_none() {
        named = json!({ "type": "attachment", "attachment": { "type": entry["attachment"]["type"], "prompt": queued, "origin": { "kind": "human" } } });
        &named
    } else {
        entry
    };
    human_messages(std::slice::from_ref(entry)).pop().map(|m| Message { text: m.text, peer: false })
}

/// The messages in the transcript between two byte offsets, oldest first, and the offset after the last whole line.
/// `queued` keeps those that arrived while a turn ran.
pub fn between(file: &str, from: u64, to: u64, queued: bool) -> Option<(Vec<Message>, u64)> {
    let mut bytes = Vec::new();
    let mut handle = File::open(file).ok()?;
    handle.seek(SeekFrom::Start(from)).ok()?;
    handle.take(to.saturating_sub(from)).read_to_end(&mut bytes).ok()?;
    let end = bytes.iter().rposition(|&b| b == b'\n').map_or(0, |at| at + 1);
    let text = String::from_utf8_lossy(&bytes[..end]);
    // A line is parsed only when it can hold a message: most of a transcript is tool output.
    let may_hold = |line: &&str| line.contains("\"queued_command\"") || (!queued && line.contains("\"type\":\"user\"") && !line.contains("\"tool_result\""));
    let found = text.lines().filter(may_hold).filter_map(|line| of_entry(&serde_json::from_str(line).ok()?)).collect();
    Some((found, from + end as u64))
}
