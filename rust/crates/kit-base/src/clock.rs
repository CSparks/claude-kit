//! The clock of one hook call: the instant and the local offset from UTC at that instant.

use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clock {
    /// Milliseconds since the epoch, as `Date.now()`.
    pub now_ms: i64,
    /// Seconds to add to UTC to read local time.
    pub utc_offset_secs: i32,
}

impl Clock {
    pub fn fixed(now_ms: i64, utc_offset_secs: i32) -> Clock {
        Clock { now_ms, utc_offset_secs }
    }

    pub fn system() -> Clock {
        let now_ms = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0);
        Clock { now_ms, utc_offset_secs: chrono::Local::now().offset().local_minus_utc() }
    }
}
