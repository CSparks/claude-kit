//! One backtick substitution as the shell reads it.

use crate::js::{self, u};

/// `from` is the unit index after the opening backtick. Returns the body with its escapes undone (`\``, `\\`, `\$`), as
/// bash does before it runs it, and the index of the closing backtick (the text length when none closes).
pub fn backtick_span(text: &[u16], from: usize) -> (Vec<u16>, usize) {
    let mut end = from;
    while end < text.len() && text[end] != u(b'`') {
        end += if text[end] == u(b'\\') { 2 } else { 1 };
    }
    let end = end.min(text.len());
    let raw = js::slice(text, from, end);
    let mut body = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        if raw[i] == u(b'\\') && raw.get(i + 1).is_some_and(|&n| js::in_set(n, "`\\$")) {
            i += 1;
        }
        body.push(raw[i]);
        i += 1;
    }
    (body, end)
}
