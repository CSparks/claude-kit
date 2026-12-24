//! A sed, perl or awk call that rewrites its file operands in place.
//!
//! sed and perl take `-i` alone, inside a cluster (`-ri`, `-0777pi`) or with a glued backup suffix (`-i.bak`); a cluster
//! letter that takes the rest of the word as its value ends the cluster. GNU sed spells it `--in-place[=suffix]`, or any
//! abbreviation down to `--i`. awk edits in place only through gawk's `inplace` library.

use std::sync::LazyLock;

use regex::Regex;

use crate::js;

pub fn is_in_place_tool(tool: &str) -> bool {
    tool.eq_ignore_ascii_case("sed") || tool.eq_ignore_ascii_case("perl")
}

pub fn is_awk_tool(tool: &str) -> bool {
    ["awk", "gawk", "mawk", "nawk"].iter().any(|name| tool.eq_ignore_ascii_case(name))
}

fn pattern(source: &str) -> Regex {
    Regex::new(source).unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
}

static LONG_IN_PLACE: LazyLock<Regex> = LazyLock::new(|| pattern(r"^--i(?:n(?:-(?:p(?:l(?:a(?:ce?)?)?)?)?)?)?(?:=[^\n\r\u{2028}\u{2029}]*)?$"));
static CLUSTER: LazyLock<Regex> = LazyLock::new(|| pattern(&format!("^-[A-Za-z0-9]+[^{}]*$", js::SPACE_CLASS)));
static AWK_WORD: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?-u:\b)(?:awk|gawk|mawk|nawk)(?-u:\b)"));

fn is_word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// True when `i?inplace` ending at a word boundary starts at byte `at` of the lower-cased text, with no word character
/// before it, or behind a `-` flag cluster.
fn inplace_at(text: &[u8], at: usize) -> bool {
    let rest = &text[at..];
    let length = if rest.starts_with(b"iinplace") {
        8
    } else if rest.starts_with(b"inplace") {
        7
    } else {
        return false;
    };
    if text.get(at + length).is_some_and(|&b| is_word_byte(b)) {
        return false;
    }
    let before = &text[..at];
    let lone = before.last().is_none_or(|&b| !is_word_byte(b));
    let flagged = before.iter().rev().find(|b| !b.is_ascii_alphabetic()) == Some(&b'-');
    lone || flagged
}

fn has_inplace(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    (0..lower.len()).any(|at| inplace_at(lower.as_bytes(), at))
}

fn cluster_edits_in_place(flag: &str, takes_rest: &str) -> bool {
    if !CLUSTER.is_match(flag) {
        return false;
    }
    for letter in flag.chars().skip(1) {
        if letter == 'i' {
            return true;
        }
        if takes_rest.contains(letter) {
            return false;
        }
    }
    false
}

/// True when the text holds an awk word followed by the word `inplace`.
pub fn awk_in_place_text(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    AWK_WORD.find_iter(&lower).any(|found| {
        let stop = lower[found.end()..].find([';', '|', '&', '\n']).map_or(lower.len(), |i| i + found.end());
        (found.end()..stop).any(|at| inplace_at(lower.as_bytes(), at))
    })
}

/// True when the call's flags (and, for awk, its program text) edit in place; `operands` holds each word as written and as
/// the shell resolves it.
pub fn edits_in_place<S: AsRef<str>>(tool: &str, operands: &[S], text: &str) -> bool {
    if is_awk_tool(tool) {
        return has_inplace(text) || operands.iter().any(|word| has_inplace(word.as_ref()));
    }
    if !is_in_place_tool(tool) {
        return false;
    }
    let takes_rest = if tool.eq_ignore_ascii_case("perl") { "MmIeEFx" } else { "ef" };
    operands.iter().any(|word| LONG_IN_PLACE.is_match(word.as_ref()) || cluster_edits_in_place(word.as_ref(), takes_rest))
}
