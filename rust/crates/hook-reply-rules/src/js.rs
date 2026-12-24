//! JavaScript pattern and string behaviour: ASCII `\w` `\d` `\b`, its own `\s`, and its line terminators.

use kit_base::jstext;

/// The members of JavaScript's `\s`, to stand inside a bracket expression.
const SPACE: &str = r"\t\n\x0B\x0C\r \x{a0}\x{1680}\x{2000}-\x{200a}\x{2028}\x{2029}\x{202f}\x{205f}\x{3000}\x{feff}";

const WORD: &str = "0-9A-Za-z_";
/// `\b` for the engine that cannot switch Unicode off.
const BOUNDARY_AROUND: &str = r"(?:(?<=[0-9A-Za-z_])(?![0-9A-Za-z_])|(?<![0-9A-Za-z_])(?=[0-9A-Za-z_]))";

/// A JavaScript pattern source in Rust's dialect. `.`, flags and `$` are the caller's to write.
fn translate(source: &str, boundary: &str) -> String {
    let mut out = String::with_capacity(source.len());
    let mut chars = source.chars();
    let mut in_class = false;
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some('s') if in_class => out.push_str(SPACE),
                Some('s') => out.push_str(&format!("[{SPACE}]")),
                Some('S') => out.push_str(&format!("[^{SPACE}]")),
                Some('w') if in_class => out.push_str(WORD),
                Some('w') => out.push_str(&format!("[{WORD}]")),
                Some('d') if in_class => out.push_str("0-9"),
                Some('d') => out.push_str("[0-9]"),
                Some('b') => out.push_str(boundary),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            },
            '[' if in_class => out.push_str(r"\["),
            '[' => {
                in_class = true;
                out.push(c);
            }
            ']' => {
                in_class = false;
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    out
}

/// A pattern without lookaround; every caller holds it in a `LazyLock`.
pub(crate) fn regex(source: &str) -> regex::Regex {
    regex::Regex::new(&translate(source, r"(?-u:\b)")).expect("a pattern of this crate compiles")
}

/// A pattern with lookaround.
pub(crate) fn fancy(source: &str) -> fancy_regex::Regex {
    fancy_regex::Regex::new(&translate(source, BOUNDARY_AROUND)).expect("a pattern of this crate compiles")
}

macro_rules! pattern {
    ($source:expr) => {{
        static PATTERN: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| $crate::js::regex($source));
        &*PATTERN
    }};
}
pub(crate) use pattern;

macro_rules! lookaround {
    ($source:expr) => {{
        static PATTERN: std::sync::LazyLock<fancy_regex::Regex> = std::sync::LazyLock::new(|| $crate::js::fancy($source));
        &*PATTERN
    }};
}
pub(crate) use lookaround;

/// `text.replace(/\s+/g, ' ').trim()`.
pub(crate) fn squash(text: &str) -> String {
    text.split(jstext::is_space).filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" ")
}

/// `text.slice(0, max)`, in the UTF-16 units JavaScript counts.
pub(crate) fn first_units(text: &str, max: usize) -> String {
    let units: Vec<u16> = text.encode_utf16().take(max).collect();
    String::from_utf16_lossy(&units)
}

pub(crate) fn units_len(text: &str) -> usize {
    text.encode_utf16().count()
}

/// A text longer than `max` units cut to `max - 1` and marked with an ellipsis.
pub(crate) fn clip(text: &str, max: usize) -> String {
    if units_len(text) <= max {
        text.to_string()
    } else {
        format!("{}…", first_units(text, max - 1))
    }
}

/// `text.split(/(?<=[.!?])\s+|\n+/)`, empty parts included.
pub(crate) fn sentences(text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut previous = None;
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        let after_stop = matches!(previous, Some('.' | '!' | '?')) && jstext::is_space(c);
        previous = Some(c);
        if !after_stop && c != '\n' {
            continue;
        }
        let mut end = at + c.len_utf8();
        while let Some(&(next, n)) = chars.peek() {
            if !(if after_stop { jstext::is_space(n) } else { n == '\n' }) {
                break;
            }
            end = next + n.len_utf8();
            previous = Some(n);
            chars.next();
        }
        parts.push(&text[start..at]);
        start = end;
    }
    parts.push(&text[start..]);
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classes_and_sentence_breaks_read_as_javascript_reads_them() {
        assert!(regex(r"^[\s#\d]+a\b").is_match("\u{a0}#1 a."));
        assert!(!regex(r"^\s$").is_match("\u{85}"));
        assert!(fancy(r"\ba\b(?!x)").is_match("éaé").unwrap());
        assert_eq!(sentences("A. B?  C\n\nD.\nE"), ["A.", "B?", "C", "D.", "E"]);
        assert_eq!(sentences("v1.2 is. "), ["v1.2 is.", ""]);
    }
}
