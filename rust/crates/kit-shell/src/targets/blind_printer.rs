//! A piece of a command whose quoting cannot be trusted that only PRINTS its words.

use std::sync::LazyLock;

use regex::Regex;

use super::pattern;
use crate::command_lead::command_name;
use crate::js::SPACE_CLASS;

static WORD_SEPARATOR: LazyLock<Regex> = LazyLock::new(|| pattern(&format!(r#"[{SPACE_CLASS}"'`]+"#)));
static BEFORE_COMMAND: LazyLock<Regex> = LazyLock::new(|| {
    let s = SPACE_CLASS;
    pattern(&format!(
        r"^(?:!|if|then|else|elif|do|while|until|\{{|[^(){s}=]*\)|[A-Za-z_][A-Za-z0-9_]*=[^\n\r\u{{2028}}\u{{2029}}]*)$"
    ))
});
static CASE_HEADER: LazyLock<Regex> = LazyLock::new(|| {
    let s = SPACE_CLASS;
    pattern(&format!(r"^[{s}]*case[{s}]+[^{s}]+[{s}]+in[{s}]+"))
});

/// True when the piece's command word is `echo` or `printf`: every other word is text the program prints and never a
/// command. A piece is one of `blind_segments`, cut again on every substitution start.
pub fn prints_only(piece: &str) -> bool {
    let piece = CASE_HEADER.replace(piece, "");
    let lead = WORD_SEPARATOR
        .split(&piece)
        .map(|w| w.trim_start_matches('('))
        .filter(|w| !w.is_empty())
        .find(|w| !BEFORE_COMMAND.is_match(w));
    lead.is_some_and(|word| {
        let name = command_name(word);
        name.eq_ignore_ascii_case("echo") || name.eq_ignore_ascii_case("printf")
    })
}
