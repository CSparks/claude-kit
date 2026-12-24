//! The JavaScript date, ordering and line-splitting behaviour the modules of this folder share.

use std::cmp::Ordering;

use kit_base::clock::Clock;
use kit_base::local_date::local_date;
use kit_base::time::{utc_day, MS_PER_DAY};

/// The characters `\s` matches, as a class for a `regex` pattern.
pub const JS_SPACE: &str = r"[\t\n\x0B\x0C\r \u{A0}\u{1680}\u{2000}-\u{200A}\u{2028}\u{2029}\u{202F}\u{205F}\u{3000}\u{FEFF}]";

/// The lines a multiline `^` and `$` see: `\n`, `\r`, U+2028 and U+2029 each end one. Yields `(byte offset, line)`.
pub fn lines_with_offsets(text: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut at = 0;
    text.split(['\n', '\r', '\u{2028}', '\u{2029}']).map(move |line| {
        let start = at;
        at += line.len() + text[start + line.len()..].chars().next().map_or(0, char::len_utf8);
        (start, line)
    })
}

/// `Date.parse` of the ISO forms `YYYY-MM-DD[(T| )HH:MM[:SS[.sss]][Z|+HH:MM]]`; a time without a zone is read as UTC.
pub fn date_parse(text: &str) -> Option<i64> {
    let day = utc_day(text.get(..10)?)? * MS_PER_DAY;
    let rest = &text[10..];
    if rest.is_empty() {
        return Some(day);
    }
    let rest = rest.strip_prefix(['T', ' '])?;
    let (clock, offset_ms) = if let Some(clock) = rest.strip_suffix('Z') {
        (clock, 0)
    } else if let Some(at) = rest.rfind(['+', '-']) {
        let (hours, minutes) = rest[at + 1..].split_once(':')?;
        let size = (two(hours)? * 60 + two(minutes)?) * 60_000;
        (&rest[..at], if rest.as_bytes()[at] == b'+' { size } else { -size })
    } else {
        (rest, 0)
    };
    let (clock, fraction) = clock.split_once('.').unwrap_or((clock, ""));
    let mut parts = clock.split(':');
    let hour = two(parts.next()?)?;
    let minute = two(parts.next()?)?;
    let second = parts.next().map_or(Some(0), two)?;
    if parts.next().is_some() || hour > 24 || minute > 59 || second > 59 || !fraction.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let millis: String = fraction.chars().chain("000".chars()).take(3).collect();
    Some(day + ((hour * 60 + minute) * 60 + second) * 1000 + millis.parse::<i64>().ok()? - offset_ms)
}

fn two(text: &str) -> Option<i64> {
    (text.len() == 2 && text.bytes().all(|b| b.is_ascii_digit())).then(|| text.parse().ok()).flatten()
}

/// `new Date(ms).toISOString()`.
pub fn iso_string(ms: i64) -> String {
    let date = local_date(Clock::fixed(ms, 0));
    let in_day = ms.rem_euclid(MS_PER_DAY);
    let (seconds, millis) = (in_day / 1000, in_day % 1000);
    format!("{date}T{:02}:{:02}:{:02}.{millis:03}Z", seconds / 3600, seconds / 60 % 60, seconds % 60)
}

const PUNCTUATION: &str = "\t\n\u{b}\u{c}\r _-,;:!?.'\"()[]{}@*/\\&#%`^+<=>|~$";

fn weight(c: char) -> (u8, u32) {
    if let Some(at) = PUNCTUATION.find(c) {
        (0, at as u32)
    } else if c.is_ascii_digit() {
        (1, u32::from(c))
    } else {
        (2, c.to_lowercase().next().map_or(0, u32::from))
    }
}

/// `String.prototype.localeCompare` for ASCII text: punctuation, then digits, then letters; case only breaks a tie,
/// lower case first. Accented and non-Latin text is ordered by code point.
pub fn locale_compare(a: &str, b: &str) -> Ordering {
    a.chars()
        .map(weight)
        .cmp(b.chars().map(weight))
        .then_with(|| a.chars().map(char::is_uppercase).cmp(b.chars().map(char::is_uppercase)))
}
