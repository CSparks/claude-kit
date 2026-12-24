//! The question-file lifecycle open -> asked -> resolved (scripts/question-asks.mjs), as text transforms over a
//! `.ai/questions/<KEY>-Q###.md` file. Resolving a question stays with the JavaScript `t resolve`.

use std::collections::HashSet;

use kit_base::jstext;
use regex::Regex;

use super::js;
use crate::js::pattern;
use crate::tickets::frontmatter::{field, split_frontmatter};
use crate::tickets::md_body::{append_under_section, stamp};

const RESOLUTION_MARK: &str = "**Resolution:**";
const Q_MARK: &str = "**Q:**";
const MIN_WORD: usize = 4;
const MIN_SHARED: usize = 3;
const MIN_SHARE: f64 = 0.6;
const STOPWORDS: &[&str] = &[
    "this", "that", "with", "from", "have", "should", "would", "could", "what", "when", "which", "there", "their", "about", "into",
    "than", "then", "does", "will", "your", "they", "been", "only", "more", "also",
];

#[derive(Clone, Debug, PartialEq)]
pub struct Ask {
    pub date: String,
    pub session: String,
}

pub fn asked_entries(text: &str) -> Vec<Ask> {
    let ask = pattern!(r"(?mR)^- \[(\d{4}-\d{2}-\d{2})(?: \d{2}:\d{2})?\] \(asked\) (\S[^\n\r\u{2028}\u{2029}]*?)\s*$");
    ask.captures_iter(text).map(|m| Ask { date: m[1].to_string(), session: m[2].to_string() }).collect()
}

/// The template says `open`; `cap`-routed questions carry the board status `todo`.
pub fn is_open_question(text: &str) -> bool {
    let fm = split_frontmatter(text).map_or("", |split| split.fm);
    matches!(field(fm, "status").as_str(), "open" | "todo" | "doing")
}

fn body_end() -> &'static Regex {
    pattern!(r"\n## |<!--")
}

fn after_mark<'a>(text: &'a str, mark: &str) -> Option<&'a str> {
    let rest = &text[text.find(mark)? + mark.len()..];
    Some(jstext::trim(body_end().find(rest).map_or(rest, |end| &rest[..end.start()])))
}

/// The recorded answer, "" while the file still carries the template placeholder.
pub fn resolution_text(text: &str) -> String {
    let unix = text.replace("\r\n", "\n");
    after_mark(&unix, RESOLUTION_MARK).filter(|body| !body.starts_with('<')).unwrap_or("").to_string()
}

pub fn question_text(text: &str) -> String {
    let unix = text.replace("\r\n", "\n");
    let body = after_mark(&unix, Q_MARK).unwrap_or("");
    let question = body.find(RESOLUTION_MARK).map_or(body, |end| &body[..end]);
    jstext::trim(&js::collapse_space(question)).to_string()
}

pub fn stamp_ask(text: &str, session: &str, now_ms: i64) -> String {
    append_under_section(text, "History", &format!("- [{}] (asked) {session}", stamp(now_ms)))
}

/// The distinctive words of a text: lower-case, at least 4 letters, no stopword.
pub fn words(text: &str) -> HashSet<String> {
    let lower = text.to_lowercase();
    let word = pattern!(r"[a-z][a-z0-9]+");
    word.find_iter(&lower).map(|m| m.as_str()).filter(|w| w.len() >= MIN_WORD && !STOPWORDS.contains(w)).map(str::to_string).collect()
}

pub fn cites_id(text: &str, id: &str) -> bool {
    Regex::new(&format!(r"(?-u:\b){}(?-u:\b)", regex::escape(id))).is_ok_and(|cited| cited.is_match(text))
}

/// True when `asked` cites `id` or shares most of its distinctive words with the file's `**Q:**`.
pub fn question_matches(asked: &str, file_text: &str, id: &str) -> bool {
    if !id.is_empty() && cites_id(asked, id) {
        return true;
    }
    let mine = words(asked);
    let theirs = words(&question_text(file_text));
    let shared = mine.iter().filter(|w| theirs.contains(*w)).count();
    shared >= MIN_SHARED && shared as f64 / mine.len() as f64 >= MIN_SHARE
}
