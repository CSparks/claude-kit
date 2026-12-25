//! What the turn since his newest message holds: the message, when it was typed, and the replies, commands and
//! dispatch prompts after it.

use std::sync::LazyLock;

use kit_base::jstext;
use kit_store::dispatch::harness_frames::harness_frame;
use kit_store::transcript::{said, Digest, Entry, Item};
use regex::Regex;

#[derive(Default)]
pub struct Asked {
    /// Empty when the newest message is a compaction summary or there is none.
    pub prompt: String,
    /// When it was typed, 0 when unknown.
    pub at_ms: i64,
    pub replies: Vec<String>,
    pub commands: Vec<String>,
    pub dispatched: Vec<String>,
}

static COMPACT: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^\s*This session is being continued from a previous conversation that ran out of context(?-u:\b)").ok());

/// A notice the harness writes in the user's place, or the summary it writes after compacting.
pub fn is_harness_prompt(text: &str) -> bool {
    harness_frame(text) || COMPACT.as_ref().is_some_and(|re| re.is_match(text))
}

pub fn asked(digest: &Digest) -> Asked {
    let mut out = Asked::default();
    for entry in digest.entries.iter().rev() {
        match entry {
            Entry::Assistant { items, .. } => {
                out.replies.push(said(items));
                for item in items {
                    let Item::Call { name, input, .. } = item else { continue };
                    let text = |key: &str| input.get(key).and_then(|v| v.as_str()).map(str::to_string);
                    out.commands.extend(text("command"));
                    if name.eq_ignore_ascii_case("agent") || name.eq_ignore_ascii_case("task") {
                        out.dispatched.extend(text("prompt"));
                    }
                }
            }
            Entry::User(user) if !user.tool_result && !user.meta && !user.elsewhere => {
                if !jstext::trim(&user.text).is_empty() && !harness_frame(&user.text) {
                    if !user.compact_summary && !is_harness_prompt(&user.text) {
                        out.prompt = user.text.clone();
                        out.at_ms = user.at_ms.unwrap_or(0);
                    }
                    break;
                }
            }
            _ => {}
        }
    }
    out.replies.reverse();
    out
}
