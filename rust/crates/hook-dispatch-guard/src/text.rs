//! JavaScript string slices, which count UTF-16 units.

/// `text.slice(0, max)`.
pub(crate) fn head16(text: &str, max: usize) -> &str {
    let mut units = 0;
    for (at, c) in text.char_indices() {
        units += c.len_utf16();
        if units > max {
            return &text[..at];
        }
    }
    text
}

/// `text.slice(-max)`.
pub(crate) fn tail16(text: &str, max: usize) -> &str {
    let mut units = 0;
    for (at, c) in text.char_indices().rev() {
        units += c.len_utf16();
        if units > max {
            return &text[at + c.len_utf8()..];
        }
    }
    text
}

/// A pattern compiled once. `{S}` is JavaScript's `\s` inside a class.
macro_rules! pattern {
    ($source:expr) => {{
        static PATTERN: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
            regex::Regex::new(&$source.replace("{S}", kit_base::jstext::SPACE_CLASS)).expect("fixed pattern")
        });
        &*PATTERN
    }};
}
pub(crate) use pattern;
