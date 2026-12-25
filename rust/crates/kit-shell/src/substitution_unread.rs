//! The substitution bodies the paren readers cannot close exactly.

use std::sync::LazyLock;

use regex::Regex;

use crate::js::SPACE_CLASS;

// A comment, a `case` clause or a heredoc hides a `)` from a quote-and-depth reader.
static UNREAD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(r"(?:^|[{SPACE_CLASS};&|(])#|(?-u:\b)case(?-u:\b)|<<"))
        .unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
});

/// A `${` its `}` has not closed.
fn open_parameter(body: &str) -> bool {
    let mut open = 0;
    let mut chars = body.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '$' && chars.next_if_eq(&'{').is_some() {
            open += 1;
        } else if c == '}' && open > 0 {
            open -= 1;
        }
    }
    open > 0
}

/// True when the text between `$(` and the first closing `)` holds a form that hides a `)`. A reader then takes the span
/// to the end of the text.
pub fn unread_span(body: &str) -> bool {
    UNREAD.is_match(body) || open_parameter(body) || (body.contains("${") && body.contains(['\\', '\'', '"']))
}
