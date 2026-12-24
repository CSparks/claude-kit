//! The user-role text the harness or a peer wrote, never the maintainer (hooks/lib/harness-frames.mjs).

use std::sync::LazyLock;

use kit_base::jstext;
use regex::Regex;
use serde_json::Value;

use super::{string_or_empty, truthy, JS_SPACE};

/// The tags the harness wraps around text it injects.
pub const WRAPPERS: [&str; 9] = [
    "cross-session-message",
    "agent-message",
    "teammate-message",
    "channel",
    "task-notification",
    "system-reminder",
    "local-command-stdout",
    "local-command-caveat",
    "user-prompt-submit-hook",
];
/// The first four wrappers are the peer ones.
const PEERS: usize = 4;
const HUMAN: &str = "human";

static OPENING: LazyLock<Regex> = LazyLock::new(|| {
    let wrappers = WRAPPERS.join("|");
    let pattern = format!(r"(?i)^[{JS_SPACE}]*(?:<(?:{wrappers})(?-u:\b)|\[SYSTEM NOTIFICATION(?-u:\b)|Stop hook feedback:)");
    Regex::new(&pattern).expect("fixed pattern")
});
static PEER: LazyLock<Regex> = LazyLock::new(|| {
    let peers = WRAPPERS[..PEERS].join("|");
    Regex::new(&format!(r"(?i)(?:^|\n)[ \t]*<(?:{peers})(?-u:\b)[^>]*>")).expect("fixed pattern")
});
static HAND_BACK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\[Subagent hand-back\]").expect("fixed pattern"));
static WRAPPED: LazyLock<fancy_regex::Regex> = LazyLock::new(|| {
    let wrappers = WRAPPERS.join("|");
    let pattern = format!(r"(?i)(^|\n)[ \t]*<({wrappers})(?![0-9A-Za-z_])[^>\n]*>[\s\S]*?(?:</\2>|$)");
    fancy_regex::Regex::new(&pattern).expect("fixed pattern")
});

pub fn harness_frame(text: &str) -> bool {
    OPENING.is_match(text) || PEER.is_match(text) || HAND_BACK.is_match(text)
}

/// The text with every wrapped block cut: what the maintainer wrote beside the frames.
pub fn own_words(text: &str) -> String {
    // A match the engine gives up on leaves the text whole.
    let cut = WRAPPED.try_replacen(text, 0, "${1}").map(|c| c.into_owned()).unwrap_or_else(|_| text.to_string());
    jstext::trim(&cut).to_string()
}

/// True for an entry whose origin names a writer other than the maintainer.
pub fn from_elsewhere(entry: &Value) -> bool {
    let kind = entry.get("origin").and_then(|o| o.get("kind"));
    truthy(kind) && string_or_empty(kind) != HUMAN
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn frames_are_told_from_typed_words() {
        assert!(harness_frame("  <system-reminder>x</system-reminder>"));
        assert!(harness_frame("[SYSTEM NOTIFICATION - x]"));
        assert!(harness_frame("Stop hook feedback: no"));
        assert!(harness_frame("note\n<agent-message from=\"a\">hi"));
        assert!(harness_frame("x [Subagent hand-back] y"));
        assert!(!harness_frame("what does <agent-message> do"));
        assert!(!harness_frame("<channels> are fine"));
    }

    #[test]
    fn own_words_cuts_the_wrapped_blocks() {
        assert_eq!(own_words("keep\n<system-reminder>\ngone\n</system-reminder>\nalso"), "keep\n\nalso");
        assert_eq!(own_words("<channel a=1>unclosed"), "");
        assert_eq!(own_words("say <channel> inline"), "say <channel> inline");
    }

    #[test]
    fn origin_decides_who_wrote_it() {
        assert!(from_elsewhere(&json!({ "origin": { "kind": "task" } })));
        assert!(!from_elsewhere(&json!({ "origin": { "kind": "human" } })));
        assert!(!from_elsewhere(&json!({})));
    }
}
