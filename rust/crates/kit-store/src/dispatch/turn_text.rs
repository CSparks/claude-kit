//! The newest maintainer message and the assistant text after it, read from a transcript (hooks/lib/turn-text.mjs).

use std::collections::HashSet;
use std::sync::LazyLock;

use kit_base::jstext;
use regex::Regex;
use serde_json::Value;

use super::harness_frames::harness_frame;
use super::JS_SPACE;
use crate::frameworks::assistant_text::Kind;
use crate::transcript::{Digest, Entry, Item, UserEntry};

static COMPACT: LazyLock<Regex> = LazyLock::new(|| {
    let pattern = format!(r"^[{JS_SPACE}]*This session is being continued from a previous conversation that ran out of context(?-u:\b)");
    Regex::new(&pattern).expect("fixed pattern")
});
static NOTICE: LazyLock<Regex> = LazyLock::new(|| {
    let pattern = format!(r"(?i)^[{JS_SPACE}]*(?:<task-notification(?-u:\b)|<system-reminder(?-u:\b)|\[SYSTEM NOTIFICATION(?-u:\b)|Stop hook feedback:)");
    Regex::new(&pattern).expect("fixed pattern")
});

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

pub fn harness_text(text: &str) -> bool {
    harness_frame(text) || COMPACT.is_match(text)
}

/// The four notice shapes the landing alert skips (hooks/lib/turn-transcript.mjs), a narrower list than [`harness_text`].
pub fn is_system_notice(text: &str) -> bool {
    NOTICE.is_match(text)
}

fn is_harness(user: &UserEntry, text: &str) -> bool {
    user.meta || user.compact_summary || harness_text(text)
}

fn is_call(item: &Item, wanted: &str) -> bool {
    matches!(item, Item::Call { id, .. } if id.as_str() == Some(wanted))
}

/// The entry holding the call and the items of that entry above it.
fn call_at<'a>(entries: &'a [Entry], id: &str) -> Option<(usize, &'a [Item])> {
    entries.iter().enumerate().find_map(|(at, entry)| match entry {
        Entry::Assistant { typed: true, items } => items.iter().position(|item| is_call(item, id)).map(|upto| (at, &items[..upto])),
        _ => None,
    })
}

/// The turn a digest holds; with `before_tool_use_id` only what precedes that call, and with `adjacent` only the prose
/// directly above it. None when the call is not in it.
pub fn turn_of(digest: &Digest, before_tool_use_id: Option<&str>, adjacent: bool) -> Option<TurnText> {
    let mut end = digest.entries.len();
    let mut above: &[Item] = &[];
    if let Some(id) = before_tool_use_id.filter(|id| !id.is_empty()) {
        let (at, own) = call_at(&digest.entries, id)?;
        end = at;
        if adjacent {
            above = own;
        }
    }
    // Entries are read newest first, so each entry's blocks are collected as a group and turned round at the end.
    let mut groups: Vec<Vec<Block>> = Vec::new();
    let mut last_user = String::new();
    let (mut stop_seen, mut cut) = (false, false);
    let mut assistant = |items: &[Item], typed: bool, stop_seen: bool, cut: &mut bool| {
        let last_call = items.iter().rposition(|item| matches!(item, Item::Call { .. })).filter(|_| typed);
        let separates = adjacent && last_call.is_some();
        if !(adjacent && *cut) {
            let from = if separates { last_call.map_or(0, |at| at + 1) } else { 0 };
            let group = items[from..].iter().filter_map(|item| {
                let Item::Prose(block) = item else { return None };
                let text = jstext::trim(&block.text).to_string();
                let kind = match block.kind {
                    Kind::Text => "text",
                    Kind::Narration => "narration",
                };
                (!text.is_empty()).then(|| Block { kind: kind.to_string(), text, after_stop: !stop_seen })
            });
            groups.push(group.collect());
        }
        *cut |= separates;
    };
    assistant(above, true, stop_seen, &mut cut);
    for entry in digest.entries[..end].iter().rev() {
        match entry {
            Entry::StopSummary => stop_seen = true,
            Entry::Assistant { typed, items } => assistant(items, *typed, stop_seen, &mut cut),
            Entry::User(user) => {
                let text = jstext::trim(&user.text);
                if user.tool_result {
                    cut = true;
                } else if !text.is_empty() && !is_harness(user, text) {
                    last_user = text.to_string();
                    break;
                }
            }
            Entry::Shown { .. } => {}
        }
    }
    let blocks: Vec<Block> = groups.into_iter().rev().flatten().collect();
    let prose = blocks.iter().map(|b| b.text.as_str()).collect::<Vec<_>>().join("\n\n");
    let newest_prose = blocks.last().map(|b| b.text.clone()).unwrap_or_default();
    Some(TurnText { last_user, prose, newest_prose, blocks })
}

/// The calls of the tools named, made in the current turn, oldest first.
pub fn calls_of(digest: &Digest, tool_names: &[&str]) -> Vec<TurnCall> {
    let denied: HashSet<&str> = digest
        .entries
        .iter()
        .filter_map(|entry| match entry {
            Entry::User(user) => Some(user.denied.iter().map(String::as_str)),
            _ => None,
        })
        .flatten()
        .collect();
    let mut turn: Vec<Vec<TurnCall>> = Vec::new();
    for entry in digest.entries.iter().rev() {
        match entry {
            Entry::User(user) if user.typed && !user.tool_result => {
                let text = jstext::trim(&user.text);
                if !text.is_empty() && !is_harness(user, text) {
                    break;
                }
            }
            Entry::Assistant { typed: true, items } => {
                let calls = items.iter().filter_map(|item| {
                    let Item::Call { id, name, input } = item else { return None };
                    tool_names.contains(&name.as_str()).then(|| TurnCall {
                        denied: denied.contains(jstext::to_json(id).as_str()),
                        id: id.clone(),
                        name: name.clone(),
                        input: input.clone(),
                    })
                });
                turn.push(calls.collect());
            }
            _ => {}
        }
    }
    turn.into_iter().rev().flatten().collect()
}

fn whole(file: &str) -> Option<Digest> {
    std::fs::read(file).ok().map(|bytes| Digest::whole(&String::from_utf8_lossy(&bytes)))
}

/// [`turn_of`] on a file read whole. None when it is unreadable or the call is not in it.
pub fn turn_text(file: &str, before_tool_use_id: Option<&str>, adjacent: bool) -> Option<TurnText> {
    turn_of(&whole(file)?, before_tool_use_id, adjacent)
}

/// [`calls_of`] on a file read whole. None when it cannot be read, which is not the same as a turn with no such call.
pub fn turn_calls(file: &str, tool_names: &HashSet<&str>) -> Option<Vec<TurnCall>> {
    let names: Vec<&str> = tool_names.iter().copied().collect();
    Some(calls_of(&whole(file)?, &names))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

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
