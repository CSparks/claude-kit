//! What the page decides without drawing anything.

pub mod activity;
pub mod chips;
pub mod hue;
pub mod lanes;
pub mod marked;
pub mod notes;
pub mod status;
pub mod tabs;
pub mod time;

/// `3 items`, `1 item`.
pub fn counted(count: usize, word: &str) -> String {
    format!("{count} {word}{}", if count == 1 { "" } else { "s" })
}

/// The number of UTF-16 units, the length a browser counts.
pub fn length(text: &str) -> usize {
    text.encode_utf16().count()
}
