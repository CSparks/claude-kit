//! Date and age primitives of the closure scanners and reminders; an unreadable input is `None`.

use chrono::NaiveDate;

use crate::jstext;
use crate::stat_cache::mtime_ms;

pub const MS_PER_DAY: i64 = 86_400_000;

/// The age of a path in whole days by modification time.
pub fn age_days(path: &str, now_ms: i64) -> Option<i64> {
    let meta = std::fs::metadata(path).ok()?;
    Some(((now_ms as f64 - mtime_ms(&meta)) / MS_PER_DAY as f64).floor() as i64)
}

/// The milliseconds of a span as a command line gives it: a whole number above 0 with `s`, `m`, `h` or `d`.
pub fn span_ms(text: &str) -> Option<i64> {
    let unit = match text.chars().last()? {
        's' => 1_000,
        'm' => 60_000,
        'h' => 3_600_000,
        'd' => MS_PER_DAY,
        _ => return None,
    };
    let count: i64 = text[..text.len() - 1].parse().ok().filter(|count| *count > 0)?;
    count.checked_mul(unit)
}

fn number(text: &str, width: usize) -> Option<u32> {
    (text.len() == width && text.bytes().all(|b| b.is_ascii_digit())).then(|| text.parse().ok()).flatten()
}

/// The UTC day number of the ISO date (`YYYY[-MM[-DD]]`) in the first ten characters. A day past the month's end
/// rolls over, as `Date.parse` does.
pub fn utc_day(date: &str) -> Option<i64> {
    let head: String = jstext::trim(date).chars().take(10).collect();
    let mut parts = head.split('-');
    let year = number(parts.next()?, 4)?;
    let month = match parts.next() {
        Some(text) => number(text, 2)?,
        None => 1,
    };
    let day = match parts.next() {
        Some(text) => number(text, 2)?,
        None => 1,
    };
    if parts.next().is_some() || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let first = NaiveDate::from_ymd_opt(year as i32, month, 1)?;
    let epoch = NaiveDate::from_ymd_opt(1970, 1, 1)?;
    Some(first.signed_duration_since(epoch).num_days() + i64::from(day) - 1)
}
