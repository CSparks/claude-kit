//! Patterns written as the JavaScript reads them: `{S}` is its `\s`, `{NS}` its `\S`.

use kit_store::tickets::js_text::JS_SPACE;
use regex::Regex;

fn expanded(source: &str) -> String {
    let not_space = format!("[^{}", &JS_SPACE[1..]);
    source.replace("{NS}", &not_space).replace("{S}", JS_SPACE)
}

/// A pattern written in this crate.
pub(crate) fn pattern(source: &str) -> Regex {
    Regex::new(&expanded(source)).unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
}

/// A pattern written in this crate that needs lookaround or a backreference.
pub(crate) fn around(source: &str) -> fancy_regex::Regex {
    fancy_regex::Regex::new(&expanded(source)).unwrap_or_else(|error| unreachable!("fixed pattern: {error}"))
}

/// A backslash path as a slash path.
pub(crate) fn slashed(path: &str) -> String {
    path.replace('\\', "/")
}

/// The pattern, compiled on first use.
macro_rules! lazy {
    ($source:expr) => {{
        static CELL: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| $crate::pattern::pattern($source));
        &*CELL
    }};
}

macro_rules! lazy_around {
    ($source:expr) => {{
        static CELL: std::sync::LazyLock<fancy_regex::Regex> = std::sync::LazyLock::new(|| $crate::pattern::around($source));
        &*CELL
    }};
}

pub(crate) use lazy;
pub(crate) use lazy_around;
