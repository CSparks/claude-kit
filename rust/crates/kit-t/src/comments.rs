//! Comments on an item and the receipts of those who read them (scripts/comments.mjs). A comment is a History line; one too
//! long for a line has its text under Notes. Its number never changes.

use std::sync::LazyLock;

use kit_base::jspath::{self, Style};
use kit_base::jstext::trim;
use kit_store::js::DOT;
use kit_store::questions::js::{utf16_len, utf16_prefix};
use kit_store::tickets::md_body::{append_under_section, stamp};
use regex::Regex;
use serde_json::{json, Value};

use crate::item_file::{find_with_front, read, write};
use crate::pattern::pattern;

const INLINE_UNITS: usize = 200;
const HEAD_UNITS: usize = 120;

static LINE: LazyLock<Regex> = LazyLock::new(|| kit_store::js::regex(&format!(r"^[-*]\s*\[([^\]]+)\]\s*\(comment\)\s*@([\w-]+):[ \t]*({DOT}*)$")));

/// The names a text calls with `@`, each once.
pub fn mentions(text: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for found in pattern!(r"@([\w-]+)").captures_iter(text) {
        if !names.contains(&found[1].to_string()) {
            names.push(found[1].to_string());
        }
    }
    names
}

/// When each comment was made, oldest first: comment 1 is the first.
pub fn times(body: &str) -> Vec<String> {
    body.split('\n').filter_map(|line| LINE.captures(line)).map(|found| trim(&found[1]).replacen(' ', "T", 1)).collect()
}

pub struct Added {
    pub body: String,
    pub number: usize,
    pub mentions: Vec<String>,
    /// The text went under Notes.
    pub is_long: bool,
}

pub fn add(body: &str, author: &str, text: &str, stamp: &str) -> Added {
    let number = times(body).len() + 1;
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let mentions = mentions(&text);
    let is_long = text.contains('\n') || utf16_len(&text) > INLINE_UNITS;
    let line = if is_long {
        let head = utf16_prefix(text.split('\n').next().unwrap_or_default(), HEAD_UNITS);
        format!("- [{stamp}] (comment) @{author}: {head} (full comment #{number} in ## Notes)")
    } else {
        format!("- [{stamp}] (comment) @{author}: {text}")
    };
    let mut body = append_under_section(body, "History", &line);
    if is_long {
        body = append_under_section(&body, "Notes", &format!("### comment #{number} [{stamp}] @{author}\n{text}"));
    }
    Added { body, number, mentions, is_long }
}

/// Puts a comment on the item `id` names. The board and the database are the caller's to bring level.
pub fn post(root: &str, id: &str, author: &str, text: &str, now_ms: i64) -> Result<Added, String> {
    let mut item = find_with_front(root, id)?;
    let added = add(&item.rest, author, text, &stamp(now_ms));
    item.rest.clone_from(&added.body);
    item.save().map(|()| added)
}

fn receipts_path(root: &str) -> String {
    jspath::join(Style::native(), &[root, ".ai", "read-receipts.json"])
}

fn receipts(path: &str) -> Value {
    let held = read(path).ok().and_then(|text| serde_json::from_str::<Value>(&text).ok());
    held.filter(|value| value["acks"].is_array()).unwrap_or_else(|| json!({ "version": 1, "acks": [] }))
}

/// Notes that `agent` read comment `reference`; true when it was noted before.
pub fn acknowledge(root: &str, reference: &str, agent: &str, comment_at: &str, now: &str) -> Result<bool, String> {
    let path = receipts_path(root);
    let mut held = receipts(&path);
    let Some(acks) = held["acks"].as_array_mut() else { return Ok(false) };
    if acks.iter().any(|ack| ack["ref"] == reference && ack["agent"] == agent) {
        return Ok(true);
    }
    acks.push(json!({ "ref": reference, "agent": agent, "ts": comment_at, "at": now }));
    let text = serde_json::to_string_pretty(&held).map_err(|why| why.to_string())?;
    write(&path, &format!("{text}\n")).map(|()| false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_comment_keeps_its_number_and_its_text() {
        let first = add("\n## History\n- [2026-01-01 00:00] (comment) ticked: x\n", "ann", "short @bob @bob", "2026-01-02 03:04");
        assert_eq!((first.number, first.is_long, first.mentions), (1, false, vec!["bob".to_string()]));
        let second = add(&first.body, "bob", "line one\r\nline two @ann", "2026-01-02 03:05");
        assert!(second.is_long && second.body.contains("@bob: line one (full comment #2 in ## Notes)"));
        assert!(second.body.contains("### comment #2 [2026-01-02 03:05] @bob\nline one\nline two @ann"));
        assert_eq!(times(&second.body), ["2026-01-02T03:04", "2026-01-02T03:05"]);
    }
}
