//! JavaScript behaviour the ported patterns need: ASCII `\w` `\d` `\b`, its own `\s`, and slices in UTF-16 units.

use regex::Regex;
use serde_json::Value;

/// The inside of the class `\s` matches in a JavaScript pattern.
pub const SPACE: &str = r"\t-\r \x{a0}\x{1680}\x{2000}-\x{200a}\x{2028}\x{2029}\x{202f}\x{205f}\x{3000}\x{feff}";

/// A JavaScript pattern source in Rust's dialect; flags and `.` are the caller's to write. Inside a class `\s`, `\w`
/// and `\d` become their contents.
pub fn translate(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    let mut chars = source.chars().peekable();
    let mut in_class = false;
    while let Some(c) = chars.next() {
        match c {
            '[' if !in_class => {
                in_class = true;
                out.push(c);
                if chars.peek() == Some(&'^') {
                    out.push('^');
                    chars.next();
                }
            }
            '[' => out.push_str(r"\["),
            ']' => {
                in_class = false;
                out.push(c);
            }
            '\\' => match chars.next() {
                Some('s') if in_class => out.push_str(SPACE),
                Some('s') => out.push_str(&format!("[{SPACE}]")),
                Some('S') => out.push_str(&format!("[^{SPACE}]")),
                Some('w') if in_class => out.push_str("0-9A-Za-z_"),
                Some('w') => out.push_str("[0-9A-Za-z_]"),
                Some('d') if in_class => out.push_str("0-9"),
                Some('d') => out.push_str("[0-9]"),
                Some('b') => out.push_str(r"(?-u:\b)"),
                Some('/') => out.push('/'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            },
            _ => out.push(c),
        }
    }
    out
}

/// Compiles a pattern written in this crate.
pub fn regex(source: &str) -> Regex {
    Regex::new(&translate(source)).expect("a pattern of this crate compiles")
}

/// A pattern compiled once.
macro_rules! re {
    ($source:expr) => {{
        static PATTERN: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| $crate::js::regex($source));
        &*PATTERN
    }};
}
pub(crate) use re;

pub fn len16(text: &str) -> usize {
    text.encode_utf16().count()
}

/// `text.slice(0, units)`.
pub fn head16(text: &str, units: usize) -> String {
    let head: Vec<u16> = text.encode_utf16().take(units).collect();
    String::from_utf16_lossy(&head)
}

/// `text.slice(-units)`.
pub fn tail16(text: &str, units: usize) -> String {
    let all: Vec<u16> = text.encode_utf16().collect();
    String::from_utf16_lossy(&all[all.len().saturating_sub(units)..])
}

/// `String(value || '')` for the text fields of a tool call.
pub fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or("")
}

/// The first of `keys` that holds a non-empty string: `a || b || c`.
pub fn first<'a>(value: &'a Value, keys: &[&str]) -> &'a str {
    keys.iter().map(|key| text(value, key)).find(|t| !t.is_empty()).unwrap_or("")
}

/// Each value once, in the order first met (`[...new Set(list)]`).
pub fn unique(list: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    list.into_iter().filter(|item| seen.insert(item.clone())).collect()
}

/// `text.replace(/\s+/g, ' ')`.
pub fn collapse(text: &str) -> String {
    re!(r"\s+").replace_all(text, " ").into_owned()
}
