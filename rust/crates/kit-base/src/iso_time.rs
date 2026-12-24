//! `toISOString` and `Date.parse` of the ISO forms the kit writes and reads.

use crate::time::{utc_day, MS_PER_DAY};

/// The furthest instant from the epoch a JavaScript `Date` holds.
const MAX_MS: i64 = 8_640_000_000_000_000;
const MS_PER_MINUTE: i64 = 60_000;

fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(month <= 2), month, day)
}

/// `new Date(ms).toISOString()`; "" for an instant no `Date` holds, where the JavaScript throws.
pub fn iso_string(ms: i64) -> String {
    if !(-MAX_MS..=MAX_MS).contains(&ms) {
        return String::new();
    }
    let (year, month, day) = civil_from_days(ms.div_euclid(MS_PER_DAY));
    let t = ms.rem_euclid(MS_PER_DAY);
    let (h, m, s, milli) = (t / 3_600_000, t / 60_000 % 60, t / 1000 % 60, t % 1000);
    let year = if (0..=9999).contains(&year) { format!("{year:04}") } else { format!("{year:+07}") };
    format!("{year}-{month:02}-{day:02}T{h:02}:{m:02}:{s:02}.{milli:03}Z")
}

fn two(text: &str) -> Option<i64> {
    (text.len() == 2 && text.bytes().all(|b| b.is_ascii_digit())).then(|| text.parse().ok()).flatten()
}

/// `HH:MM[:SS[.fff]]` in milliseconds; `24:00` is the day's end.
fn of_day(clock: &str) -> Option<i64> {
    let (clock, fraction) = match clock.split_once('.') {
        Some((_, "")) => return None,
        Some(parts) => parts,
        None => (clock, ""),
    };
    let mut parts = clock.split(':');
    let hour = two(parts.next()?)?;
    let minute = two(parts.next()?)?;
    let second = parts.next().map_or(Some(0), two)?;
    if parts.next().is_some() || !fraction.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let millis: i64 = fraction.chars().chain("000".chars()).take(3).collect::<String>().parse().ok()?;
    let day_end = hour == 24 && minute == 0 && second == 0 && millis == 0;
    (day_end || (hour < 24 && minute < 60 && second < 60)).then(|| ((hour * 60 + minute) * 60 + second) * 1000 + millis)
}

/// `Date.parse` of `YYYY-MM-DD[(T| )HH:MM[:SS[.fff]][Z|±HH:MM]]`: a date alone is UTC, a time with no zone is local at
/// `utc_offset_secs`. `None` for any other text.
pub fn date_parse(text: &str, utc_offset_secs: i32) -> Option<i64> {
    let date = text.get(..10)?;
    if date.len() != date.trim().len() || date.matches('-').count() != 2 {
        return None;
    }
    let day = utc_day(date)? * MS_PER_DAY;
    let rest = &text[10..];
    if rest.is_empty() {
        return Some(day);
    }
    let rest = rest.strip_prefix(['T', ' '])?;
    let (clock, offset_ms) = if let Some(clock) = rest.strip_suffix('Z') {
        (clock, 0)
    } else if let Some(at) = rest.rfind(['+', '-']) {
        let (hours, minutes) = rest[at + 1..].split_once(':')?;
        let (hours, minutes) = (two(hours)?, two(minutes)?);
        if hours > 23 || minutes > 59 {
            return None;
        }
        let size = (hours * 60 + minutes) * MS_PER_MINUTE;
        (&rest[..at], if rest.as_bytes()[at] == b'+' { size } else { -size })
    } else {
        (rest, i64::from(utc_offset_secs) * 1000)
    };
    Some(day + of_day(clock)? - offset_ms)
}
