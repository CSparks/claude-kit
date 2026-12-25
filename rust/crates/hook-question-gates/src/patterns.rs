//! A fixed pattern compiled once.

macro_rules! pattern {
    ($text:expr) => {{
        static COMPILED: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new($text).expect("fixed pattern"));
        &*COMPILED
    }};
}
pub(crate) use pattern;
