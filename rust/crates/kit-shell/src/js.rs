//! JavaScript string semantics the ported readers depend on: indexes in UTF-16 units, the `\s` and `\w` classes of a
//! non-unicode regex, and reads past either end that yield nothing.

use std::borrow::Cow;

pub use kit_base::jstext::{is_space, trim};

/// The members of JavaScript's `\s`, to stand inside a bracket expression of the `regex` and `fancy-regex` crates.
pub const SPACE_CLASS: &str = r"\t\n\x0B\x0C\r \u{A0}\u{1680}\u{2000}-\u{200A}\u{2028}\u{2029}\u{202F}\u{205F}\u{3000}\u{FEFF}";

pub fn is_space_unit(u: u16) -> bool {
    char::from_u32(u32::from(u)).is_some_and(is_space)
}

/// `\w`: ASCII letters, digits and underscore.
pub fn is_word_unit(u: u16) -> bool {
    u < 128 && ((u as u8).is_ascii_alphanumeric() || u == u16::from(b'_'))
}

pub fn trim_end(text: &str) -> &str {
    text.trim_end_matches(is_space)
}

/// `text.split(/\s+/).filter(Boolean)`.
pub fn split_space(text: &str) -> impl Iterator<Item = &str> {
    text.split(is_space).filter(|part| !part.is_empty())
}

pub fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// The string of a unit slice; half of a surrogate pair reads as U+FFFD.
pub fn string(units: &[u16]) -> String {
    String::from_utf16_lossy(units)
}

/// The unit of an ASCII character.
pub const fn u(c: u8) -> u16 {
    c as u16
}

/// `text[i]`, where `i` may be before the start or past the end.
pub fn at(text: &[u16], i: isize) -> Option<u16> {
    usize::try_from(i).ok().and_then(|i| text.get(i).copied())
}

/// True when the unit at `i` is the ASCII character `c`.
pub fn is(text: &[u16], i: usize, c: u8) -> bool {
    text.get(i) == Some(&u16::from(c))
}

/// True when the unit is one of the ASCII characters of `set`.
pub fn in_set(unit: u16, set: &str) -> bool {
    set.bytes().any(|b| u16::from(b) == unit)
}

/// `text.startsWith(ascii, from)`.
pub fn starts_with(text: &[u16], from: usize, ascii: &str) -> bool {
    ascii.bytes().enumerate().all(|(i, b)| text.get(from + i) == Some(&u16::from(b)))
}

/// `text.indexOf(c, from)` for one ASCII character.
pub fn find(text: &[u16], c: u8, from: usize) -> Option<usize> {
    let want = u16::from(c);
    text.get(from..)?.iter().position(|&unit| unit == want).map(|i| i + from)
}

/// `text.slice(from, to)` with both ends clamped to the text.
pub fn slice(text: &[u16], from: usize, to: usize) -> &[u16] {
    let to = to.min(text.len());
    &text[from.min(to)..to]
}

/// The UTF-16 index of the byte offset `byte` of `text`.
pub fn unit_index(text: &str, byte: usize) -> usize {
    text.char_indices().take_while(|(i, _)| *i < byte).map(|(_, c)| c.len_utf16()).sum()
}

/// `text.replace(/.*[\\/]/, '')`: on the first line that holds a separator, the line's text up to its last one dropped.
pub fn drop_path(text: &str) -> Cow<'_, str> {
    let mut start = 0;
    for line in text.split_inclusive(['\n', '\r', '\u{2028}', '\u{2029}']) {
        if let Some(sep) = line.rfind(['\\', '/']) {
            let tail = &text[start + sep + 1..];
            return if start == 0 { Cow::Borrowed(tail) } else { Cow::Owned(format!("{}{tail}", &text[..start])) };
        }
        start += line.len();
    }
    Cow::Borrowed(text)
}
