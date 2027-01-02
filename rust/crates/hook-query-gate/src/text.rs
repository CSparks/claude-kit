//! The string steps every message and reader of the gate shares.

use kit_base::jstext;
use kit_shell::js;
use regex::Regex;
use serde_json::Value;

/// A character JavaScript's `.` matches.
pub const DOT: &str = r"[^\n\r\x{2028}\x{2029}]";

/// The longest command line a refusal prints whole.
const SHOWN_WIDTH: usize = 120;
const ELLIPSIS: &str = "...";

/// A fixed pattern of this crate, with `{S}` for the members of JavaScript's `\s` and `{DOT}` for its `.`.
pub fn pattern(source: &str) -> Regex {
    let source = source.replace("{S}", js::SPACE_CLASS).replace("{DOT}", DOT);
    Regex::new(&source).unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
}

/// The argument without one quote at either end.
pub fn unquote(arg: &str) -> &str {
    let arg = arg.strip_prefix(['"', '\'']).unwrap_or(arg);
    arg.strip_suffix(['"', '\'']).unwrap_or(arg)
}

/// The text cut to the printed width, counted in UTF-16 units.
pub fn trunc(text: &str) -> String {
    let units = js::units(text);
    if units.len() > SHOWN_WIDTH {
        format!("{}{ELLIPSIS}", js::string(&units[..SHOWN_WIDTH - ELLIPSIS.len()]))
    } else {
        text.to_string()
    }
}

/// `JSON.stringify(text)`.
pub fn json(text: &str) -> String {
    jstext::to_json(&Value::from(text))
}

/// The word after the last path separator, lower case.
pub fn base_name(word: &str) -> String {
    js::drop_path(word).to_lowercase()
}

/// The segment up to the paren that closes a substitution or subshell it did not open: what follows belongs to the command
/// around it, so `head -1) out.exe` reads no out.exe. A `case` arm's paren ends its first word and stays.
pub fn before_outer_closer(segment: &str) -> &str {
    let (mut quote, mut depth, mut escaped, mut past_word) = (None, 0usize, false, false);
    for (at, c) in segment.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match (quote, c) {
            (Some(open), _) if c == open => quote = None,
            (Some('\''), _) => {}
            (_, '\\') => escaped = true,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '(') => depth += 1,
            (None, ')') if depth > 0 => depth -= 1,
            (None, ')') if past_word => return &segment[..at],
            (None, _) => past_word |= c.is_whitespace() && at > 0,
        }
    }
    segment
}

/// `\` written as `/`.
pub fn slashed(path: &str) -> String {
    path.replace('\\', "/")
}

/// `file` with a leading tilde read as the shell reads it: the home folder, unless `command` writes it in quotes.
pub fn home_path(file: &str, command: &str, home: &str) -> String {
    let quoted = ['"', '\''].iter().any(|quote| command.contains(&format!("{quote}{file}")));
    match file.strip_prefix('~') {
        Some(rest) if !quoted && (rest.is_empty() || rest.starts_with(['/', '\\'])) => slashed(&format!("{home}{rest}")),
        _ => file.to_string(),
    }
}

/// The words that are not flags, one quote at either end removed.
pub fn positionals(argv: &[String]) -> Vec<String> {
    argv.iter().filter(|a| !a.starts_with('-')).map(|a| unquote(a).to_string()).collect()
}
