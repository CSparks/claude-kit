//! The comment-aware, CRLF-tolerant frontmatter parser (scripts/frontmatter.mjs). A leading byte-order mark is allowed.

use std::borrow::Cow;
use std::sync::LazyLock;

use kit_base::jstext;
use regex::Regex;

use super::js_text::lines_with_offsets;

static BLOCK: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"\A(\u{FEFF}?---\r?\n)([\s\S]*?)(\r?\n---)").ok());

/// A file split so that `open + fm + close + rest` is the file again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Split<'a> {
    pub open: &'a str,
    pub fm: &'a str,
    pub close: &'a str,
    pub rest: &'a str,
}

pub fn split_frontmatter(text: &str) -> Option<Split<'_>> {
    let found = BLOCK.as_ref()?.captures(text)?;
    Some(Split {
        open: found.get(1)?.as_str(),
        fm: found.get(2)?.as_str(),
        close: found.get(3)?.as_str(),
        rest: &text[found.get(0)?.end()..],
    })
}

/// The frontmatter's inner text, "" when the file has none.
pub fn frontmatter_block(text: &str) -> &str {
    split_frontmatter(text).map_or("", |split| split.fm)
}

/// Drops a trailing YAML comment; a `#` inside brackets or quotes is a value character.
pub fn strip_comment(raw: &str) -> &str {
    let mut depth = 0u32;
    let mut quote = None;
    let mut previous = None;
    for (at, c) in raw.char_indices() {
        if let Some(open) = quote {
            if c == open {
                quote = None;
            }
        } else {
            match c {
                '"' | '\'' => quote = Some(c),
                '[' => depth += 1,
                ']' => depth = depth.saturating_sub(1),
                '#' if depth == 0 && previous.is_none_or(jstext::is_space) => return &raw[..at],
                _ => {}
            }
        }
        previous = Some(c);
    }
    raw
}

fn unquote(text: &str) -> &str {
    let text = text.strip_prefix(['"', '\'']).unwrap_or(text);
    text.strip_suffix(['"', '\'']).unwrap_or(text)
}

/// What stands behind `key:`, a comment included.
fn whole_value<'a>(fm: &'a str, key: &str) -> Option<&'a str> {
    let value = lines_with_offsets(fm).find_map(|(_, line)| line.strip_prefix(key)?.strip_prefix(':'))?;
    Some(value.trim_start_matches([' ', '\t']))
}

fn raw_value<'a>(fm: &'a str, key: &str) -> Option<&'a str> {
    Some(jstext::trim(strip_comment(whole_value(fm, key)?)))
}

/// The end of a scalar that [`field`] leaves out as a comment, `None` when it leaves nothing out.
pub fn comment_of<'a>(fm: &'a str, key: &str) -> Option<&'a str> {
    let value = whole_value(fm, key)?;
    Some(jstext::trim(&value[strip_comment(value).len()..])).filter(|cut| !cut.is_empty())
}

/// `text` as the value of a key: in quotes when [`field`] would take its end for a comment.
pub fn scalar(text: &str) -> Cow<'_, str> {
    if strip_comment(text).len() == text.len() {
        return Cow::Borrowed(text);
    }
    ['"', '\''].into_iter().find(|quote| !text.contains(*quote)).map_or(Cow::Borrowed(text), |quote| Cow::Owned(format!("{quote}{text}{quote}")))
}

/// A frontmatter scalar, comment-stripped, trimmed and unquoted; "" when absent.
pub fn field(fm: &str, key: &str) -> String {
    raw_value(fm, key).map(unquote).unwrap_or_default().to_string()
}

/// The block with a scalar set in place, or added at its end when the key is absent. The line keeps its own ending.
pub fn set_field(fm: &str, key: &str, value: &str) -> String {
    let held = lines_with_offsets(fm).find(|(_, line)| line.strip_prefix(key).is_some_and(|rest| rest.starts_with(':')));
    match held {
        Some((at, line)) => format!("{}{key}: {value}{}", &fm[..at], &fm[at + line.len()..]),
        None => format!("{fm}\n{key}: {value}"),
    }
}

/// An inline list (`links: [A, B]`) or one bare scalar.
pub fn list_field(fm: &str, key: &str) -> Vec<String> {
    let Some(raw) = raw_value(fm, key).filter(|raw| !raw.is_empty()) else {
        return Vec::new();
    };
    let raw = raw.strip_prefix('[').unwrap_or(raw);
    let raw = raw.strip_suffix(']').unwrap_or(raw);
    raw.split(',').map(|item| unquote(jstext::trim(item))).filter(|item| !item.is_empty()).map(str::to_string).collect()
}
