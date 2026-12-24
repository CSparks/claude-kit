//! The file names a diff's headers give: plain, space-holding (up to a tab or the line's end) and git's C-style quoted
//! form.

use std::collections::HashSet;
use std::sync::LazyLock;

use regex::Regex;

use crate::js::{self, SPACE_CLASS};
use crate::targets::pattern;

const DEV_NULL: &str = "/dev/null";
pub(super) const HEADER_TEXT_LIMIT: usize = 1 << 22;
const DIFF_GIT_LINE: &str = "diff --git ";
const NAME_LINES: [&str; 3] = ["+++ ", "--- ", "*** "];
const HUNK_STARTS: [&str; 2] = ["@@ ", "***************"];

static DIFF_GIT: LazyLock<Regex> = LazyLock::new(|| {
    let s = SPACE_CLASS;
    pattern(&format!(r#"diff --git ([^{s}\\'"]+) ([^{s}\\'"]+)"#))
});
static FILE_HEADER: LazyLock<Regex> =
    LazyLock::new(|| pattern(&format!(r#"(?:\+\+\+|---) ([^{SPACE_CLASS}\\'"]+)"#)));
static SPACED_FILE: LazyLock<Regex> = LazyLock::new(|| pattern(r" .*\.[A-Za-z0-9]{1,6}$|^[^ ]*\.[A-Za-z0-9]{1,6} "));

pub(super) struct Headers {
    pub targets: Vec<String>,
    /// A quoted name that does not decode, or a hunk with no name to say which file it changes.
    pub unreadable: bool,
}

fn unquote(text: &str) -> &str {
    let text = text.strip_prefix(['"', '\'']).unwrap_or(text);
    text.strip_suffix(['"', '\'']).unwrap_or(text)
}

fn stripped_path(token: &str, strip: f64) -> String {
    if token == DEV_NULL {
        return String::new();
    }
    let parts: Vec<&str> = unquote(token).split('/').collect();
    let last = (parts.len() - 1) as f64;
    // `Array.slice`: NaN starts at zero, a negative start counts from the end.
    let start = if strip.is_nan() { 0.0 } else { strip.min(last).trunc() };
    let start = if start < 0.0 { (parts.len() as f64 + start).max(0.0) } else { start };
    parts[start as usize..].join("/")
}

/// The name in the C-style quotes `text` opens with, and the text behind the closing quote.
fn c_quoted(text: &str) -> Option<(String, &str)> {
    let bytes = text.as_bytes();
    let mut name = Vec::new();
    let mut i = 1;
    while i < bytes.len() {
        match bytes[i] {
            b'"' => return Some((String::from_utf8_lossy(&name).into_owned(), &text[i + 1..])),
            b'\\' => {
                i += 1;
                let escaped = *bytes.get(i)?;
                if escaped.is_ascii_digit() {
                    let octal = text.get(i..i + 3)?;
                    name.push(u8::from_str_radix(octal, 8).ok()?);
                    i += 2;
                } else {
                    name.push(match escaped {
                        b'\\' | b'"' => escaped,
                        b'a' => 7,
                        b'b' => 8,
                        b't' => b'\t',
                        b'n' => b'\n',
                        b'v' => 11,
                        b'f' => 12,
                        b'r' => b'\r',
                        _ => return None,
                    });
                }
            }
            byte => name.push(byte),
        }
        i += 1;
    }
    None
}

// The names one header line holds beyond what the plain patterns read; `None` for a quoted name that does not decode.
fn line_names(line: &str) -> Option<Vec<String>> {
    if let Some(rest) = line.strip_prefix(DIFF_GIT_LINE) {
        if rest.starts_with('"') {
            let (first, behind) = c_quoted(rest)?;
            let behind = behind.trim_start();
            let second = if behind.starts_with('"') { c_quoted(behind)?.0 } else { behind.to_string() };
            return Some(vec![first, second]);
        }
        if let Some(at) = rest.find(" \"") {
            return Some(vec![rest[..at].to_string(), c_quoted(&rest[at + 1..])?.0]);
        }
        let halves = rest.match_indices(" b/").flat_map(|(at, _)| [&rest[..at], &rest[at + 1..]]);
        return Some(halves.filter(|n| SPACED_FILE.is_match(n)).map(str::to_string).collect());
    }
    let Some(rest) = NAME_LINES.iter().find_map(|start| line.strip_prefix(start)) else { return Some(Vec::new()) };
    if rest.starts_with('"') {
        return Some(vec![c_quoted(rest)?.0]);
    }
    let name = rest.split('\t').next().unwrap_or("").trim_end();
    Some(SPACED_FILE.is_match(name).then(|| name.to_string()).into_iter().collect())
}

/// The file paths the diff headers in `text` name, `strip` leading components removed.
pub(super) fn read_headers(text: &str, strip: f64) -> Headers {
    let cut;
    let body = if text.len() <= HEADER_TEXT_LIMIT {
        text
    } else {
        cut = js::string(js::slice(&js::units(text), 0, HEADER_TEXT_LIMIT));
        &cut
    };
    let mut tokens: Vec<String> = Vec::new();
    for found in DIFF_GIT.captures_iter(body) {
        tokens.extend([1, 2].into_iter().filter_map(|i| found.get(i)).map(|m| m.as_str().to_string()));
    }
    tokens.extend(FILE_HEADER.captures_iter(body).filter_map(|c| c.get(1)).map(|m| m.as_str().to_string()));
    let mut unreadable = false;
    for line in body.lines() {
        match line_names(line) {
            Some(names) => tokens.extend(names),
            None => unreadable = true,
        }
    }
    let mut seen = HashSet::new();
    let paths = tokens.iter().map(|t| stripped_path(t, strip));
    let targets: Vec<String> = paths.filter(|p| !p.is_empty() && seen.insert(p.clone())).collect();
    let hunk = || body.lines().any(|line| HUNK_STARTS.iter().any(|start| line.starts_with(start)));
    let unreadable = unreadable || (targets.is_empty() && hunk());
    Headers { targets, unreadable }
}
