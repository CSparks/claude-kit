//! The comments people and agents leave on an item (scripts/comments.mjs): a History line each, its text under Notes when
//! it is too long for a line. Which of them an agent has read stands in a file beside the store.

use std::collections::HashMap;
use std::sync::LazyLock;

use kit_base::jspath::{self, Style};
use kit_base::jstext::trim;
use regex::Regex;
use serde_json::Value;

const RECEIPTS: &str = "read-receipts.json";

static LINE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[-*]\s*\[([^\]]+)\]\s*\(comment\)\s*@([A-Za-z0-9_-]+):[ \t]*(.*)$").expect("fixed pattern"));
static SPILL_HEAD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^###\s+comment\s+#([0-9]+)(?-u:\b)").expect("fixed pattern"));
static HEADING: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^#{2,3}\s").expect("fixed pattern"));
static MENTION: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"@([A-Za-z0-9_-]+)").expect("fixed pattern"));

#[derive(Debug, PartialEq)]
pub struct Comment {
    /// 1 for the item's first comment; a comment keeps its number.
    pub ordinal: usize,
    pub ts: String,
    pub author: String,
    /// The whole text: the block in Notes when the History line only names it.
    pub text: String,
}

impl Comment {
    /// True when the text calls `name` with `@`, whatever the letter case.
    pub fn mentions(&self, name: &str) -> bool {
        let wanted = name.to_lowercase();
        MENTION.captures_iter(&self.text).any(|found| found[1].to_lowercase() == wanted)
    }
}

/// Every authored comment of an item's body, oldest first.
pub fn parse_comments(body: &str) -> Vec<Comment> {
    let lines: Vec<&str> = body.split('\n').map(|line| line.strip_suffix('\r').unwrap_or(line)).collect();
    let mut spills = HashMap::new();
    for (at, line) in lines.iter().enumerate() {
        let Some(number) = SPILL_HEAD.captures(line).and_then(|c| c[1].parse::<usize>().ok()) else { continue };
        let text: Vec<&str> = lines[at + 1..].iter().take_while(|l| !HEADING.is_match(l)).copied().collect();
        spills.insert(number, trim(&text.join("\n")).to_string());
    }
    lines
        .iter()
        .filter_map(|line| LINE.captures(line))
        .enumerate()
        .map(|(at, c)| Comment {
            ordinal: at + 1,
            ts: trim(&c[1]).to_string(),
            author: c[2].to_string(),
            text: spills.get(&(at + 1)).cloned().unwrap_or_else(|| trim(&c[3]).to_string()),
        })
        .collect()
}

/// The comments `agent` has read, each as `<item id>#<number>`. A file that is missing or damaged holds none.
pub fn acknowledged(root: &str, agent: &str) -> Vec<String> {
    let file = jspath::join(Style::native(), &[root, ".ai", RECEIPTS]);
    let held = kit_base::local_files::read(&file).ok().and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok()).unwrap_or_default();
    let acks = held["acks"].as_array().map(Vec::as_slice).unwrap_or_default();
    acks.iter().filter(|ack| ack["agent"] == agent).filter_map(|ack| ack["ref"].as_str()).map(str::to_string).collect()
}
