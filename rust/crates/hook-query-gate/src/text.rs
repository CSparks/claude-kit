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

/// `\` written as `/`.
pub fn slashed(path: &str) -> String {
    path.replace('\\', "/")
}

/// The words that are not flags, one quote at either end removed.
pub fn positionals(argv: &[String]) -> Vec<String> {
    argv.iter().filter(|a| !a.starts_with('-')).map(|a| unquote(a).to_string()).collect()
}
