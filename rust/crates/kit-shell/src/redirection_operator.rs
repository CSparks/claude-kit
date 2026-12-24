//! Whether a `|` or `&` is a character of a redirection operator rather than a command boundary.

use crate::js::{at, u};

/// True for the `|` of `>|` and the `&` of `>&`, `<&`, `&>` and `&>>`; false for every other `|` and `&`.
pub fn belongs_to_redirection(text: &[u16], i: usize) -> bool {
    let before = at(text, i as isize - 1);
    match text.get(i) {
        Some(&c) if c == u(b'|') => before == Some(u(b'>')),
        Some(&c) if c == u(b'&') => before == Some(u(b'>')) || before == Some(u(b'<')) || text.get(i + 1) == Some(&u(b'>')),
        _ => false,
    }
}
