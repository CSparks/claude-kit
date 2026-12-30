//! Patterns written the way JavaScript reads them, each compiled once.

macro_rules! pattern {
    ($source:expr) => {{
        static PATTERN: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| kit_store::js::regex($source));
        &*PATTERN
    }};
}
pub(crate) use pattern;
