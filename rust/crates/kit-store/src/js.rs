//! The JavaScript behaviour the ported patterns and parsers need: ASCII `\w` `\d` `\b`, its own `\s`, `Number` and
//! `Date.parse`.

use chrono::{DateTime, NaiveDate, NaiveDateTime, SecondsFormat};
use regex::Regex;

/// The inside of the class `\s` matches in a JavaScript pattern.
const SPACE: &str = r"\t-\r \x{a0}\x{1680}\x{2000}-\x{200a}\x{2028}\x{2029}\x{202f}\x{205f}\x{3000}\x{feff}";
/// What `.` matches in a JavaScript pattern.
pub const DOT: &str = r"[^\n\r\x{2028}\x{2029}]";

/// A JavaScript pattern source in Rust's dialect. `.`, flags and `$` are the caller's to write.
pub fn translate(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    let mut chars = source.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('s') => out.push_str(&format!("[{SPACE}]")),
            Some('S') => out.push_str(&format!("[^{SPACE}]")),
            Some('w') => out.push_str("[0-9A-Za-z_]"),
            Some('d') => out.push_str("[0-9]"),
            Some('b') => out.push_str(r"(?-u:\b)"),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

/// Compiles a pattern written in this crate; every caller holds it in a `LazyLock`.
pub fn regex(source: &str) -> Regex {
    Regex::new(&translate(source)).expect("a pattern of this crate compiles")
}

macro_rules! pattern {
    ($source:expr) => {{
        static PATTERN: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| $crate::js::regex($source));
        &*PATTERN
    }};
}
pub(crate) use pattern;

/// `Number(text)`; NaN for what JavaScript cannot read as one.
pub fn number(text: &str) -> f64 {
    let t = kit_base::jstext::trim(text);
    if t.is_empty() {
        return 0.0;
    }
    let radix = match t.get(..2) {
        Some("0x" | "0X") => 16,
        Some("0o" | "0O") => 8,
        Some("0b" | "0B") => 2,
        _ => 10,
    };
    if radix != 10 {
        return u64::from_str_radix(&t[2..], radix).map_or(f64::NAN, |n| n as f64);
    }
    match t {
        "Infinity" | "+Infinity" => f64::INFINITY,
        "-Infinity" => f64::NEG_INFINITY,
        _ if t.bytes().all(|b| b.is_ascii_digit() || b"+-.eE".contains(&b)) => t.parse().unwrap_or(f64::NAN),
        _ => f64::NAN,
    }
}

/// `new Date(ms).toISOString()`; empty outside the years chrono holds.
pub fn iso_string(ms: i64) -> String {
    DateTime::from_timestamp_millis(ms).map_or_else(String::new, |at| at.to_rfc3339_opts(SecondsFormat::Millis, true))
}

/// `Date.parse` of the ISO forms the kit writes; a date and time with no zone is local, a date alone is UTC.
pub fn date_parse(text: &str, utc_offset_secs: i32) -> Option<i64> {
    if let Ok(at) = DateTime::parse_from_rfc3339(text) {
        return Some(at.timestamp_millis());
    }
    if let Ok(day) = NaiveDate::parse_from_str(text, "%Y-%m-%d") {
        return Some(day.and_hms_opt(0, 0, 0)?.and_utc().timestamp_millis());
    }
    let (body, offset) = match text.strip_suffix('Z') {
        Some(body) => (body, 0),
        None => (text, utc_offset_secs),
    };
    let at = ["%Y-%m-%dT%H:%M:%S%.f", "%Y-%m-%d %H:%M:%S%.f", "%Y-%m-%dT%H:%M", "%Y-%m-%d %H:%M"]
        .iter()
        .find_map(|format| NaiveDateTime::parse_from_str(body, format).ok())?;
    Some(at.and_utc().timestamp_millis() - i64::from(offset) * 1000)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_dates_and_classes_read_as_javascript_reads_them() {
        assert_eq!(number(" 0x10 "), 16.0);
        assert!(number("12px").is_nan());
        assert_eq!(date_parse("2026-12-24T17:39:31Z", 3600), Some(1798133971000));
        assert_eq!(date_parse("2026-12-24T17:39", 3600), Some(date_parse("2026-12-24T16:39Z", 0).unwrap()));
        assert_eq!(iso_string(1798133971000), "2026-12-24T17:39:31.000Z");
        let re = regex(r"^a\s\w+\b$");
        assert!(re.is_match("a\u{a0}b_1"));
        assert!(!re.is_match("a\u{85}b"));
    }
}
