//! Where a segment's command word starts. The command word must follow only grouping characters and bare `NAME=value`
//! assignments (no quote, escape or substitution in a value). A redirect or any other prefix leaves no command word, so
//! the segment is judged word by word.

use std::sync::LazyLock;

use regex::Regex;

use super::pattern;
use crate::js::{self, SPACE_CLASS};

static COMMAND_PREFIX: LazyLock<Regex> = LazyLock::new(|| {
    let s = SPACE_CLASS;
    pattern(&format!(r"^[{s}({{]*(?:[A-Za-z_][A-Za-z0-9_]*=[A-Za-z0-9_.:/+,%@-]*[{s}]+)*"))
});

/// The words from the command word on, or none; `at` is a word's UTF-16 index in `text`.
pub fn from_command_word_on<'a, T>(words: &'a [T], at: impl Fn(&T) -> usize, text: &str) -> &'a [T] {
    let matched = COMMAND_PREFIX.find(text).map_or(0, |m| m.end());
    let prefix = js::unit_index(text, matched);
    match words.iter().position(|w| at(w) >= prefix) {
        Some(found) if at(&words[found]) == prefix => &words[found..],
        _ => &[],
    }
}
