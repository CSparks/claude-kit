//! The local calendar date as `YYYY-MM-DD`.

use chrono::{DateTime, Datelike};

use crate::clock::Clock;

pub fn local_date(clock: Clock) -> String {
    let local_ms = clock.now_ms + i64::from(clock.utc_offset_secs) * 1000;
    let date = DateTime::from_timestamp_millis(local_ms).unwrap_or_default();
    format!("{}-{:02}-{:02}", date.year(), date.month(), date.day())
}
