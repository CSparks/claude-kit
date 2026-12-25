//! Where a line names node or python in its raw text. A node mention is exempt only as a module specifier: a quote that
//! follows `from`, `import` or `require(`, then `node:word` and the closing quote.
//!
//! JavaScript's pattern needs a variable-length lookbehind, so the node half is walked by hand. The text is matched with
//! its ASCII letters lowered.

use std::sync::LazyLock;

use regex::Regex;

use crate::js::{self, SPACE_CLASS};

/// `node(?:js)?(?:\.exe)?`, the lengths in the order a backtracking engine tries them.
const NODE_NAMES: [&str; 4] = ["nodejs.exe", "nodejs", "node.exe", "node"];

fn pattern(source: &str) -> Regex {
    Regex::new(source).unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
}

static IMPORT_QUOTE: LazyLock<Regex> = LazyLock::new(|| {
    let s = SPACE_CLASS;
    pattern(&format!(
        r#"(?:(?-u:\b)from|(?-u:\b)import|(?-u:\b)require[{s}]*\(|(?-u:\b)import[{s}]*\()[{s}]*['"`]\z"#
    ))
});
static SPECIFIER_TAIL: LazyLock<Regex> = LazyLock::new(|| pattern(r#"^:[A-Za-z0-9_/]+['"`]"#));
static OTHER_NAME: LazyLock<fancy_regex::Regex> = LazyLock::new(|| {
    fancy_regex::Regex::new(r"^(?:python[0-9.]*|pypy[0-9.]*|py)(?:\.exe)?(?![A-Za-z0-9_-])")
        .unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
});

fn word_or_dash(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'-'
}

/// The byte length of the node mention at `p`.
fn node_at(text: &str, p: usize) -> Option<usize> {
    let rest = &text[p..];
    let mut imported = None;
    NODE_NAMES.iter().find_map(|name| {
        if !rest.starts_with(name) || rest.as_bytes().get(name.len()).is_some_and(|&b| word_or_dash(b)) {
            return None;
        }
        let quoted = *imported.get_or_insert_with(|| IMPORT_QUOTE.is_match(&text[..p]));
        (!quoted || !SPECIFIER_TAIL.is_match(&rest[name.len()..])).then_some(name.len())
    })
}

fn other_at(text: &str, p: usize) -> Option<usize> {
    let rest = &text[p..];
    if !rest.starts_with("py") {
        return None;
    }
    OTHER_NAME.find(rest).ok().flatten().map(|m| m.end())
}

/// The UTF-16 ranges of every mention, in order.
pub fn interpreter_mentions(text: &str) -> Vec<(usize, usize)> {
    let lower = text.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let mut out = Vec::new();
    let mut p = 0;
    while p < bytes.len() {
        let starts = matches!(bytes[p], b'n' | b'p')
            && !p.checked_sub(1).is_some_and(|q| word_or_dash(bytes[q]) || bytes[q] == b'.');
        let found = if starts { node_at(&lower, p).or_else(|| other_at(&lower, p)) } else { None };
        match found {
            Some(len) => {
                out.push((js::unit_index(&lower, p), js::unit_index(&lower, p + len)));
                p += len;
            }
            None => p += 1,
        }
    }
    out
}
