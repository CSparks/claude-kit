//! What the hooks read of the inbox verbs (scripts/q-inbox.mjs): the capture age and the confirmation threshold. The
//! listing verbs belong to the `q` command and stay JavaScript.

use chrono::{Days, Months, NaiveDate};

use crate::js::pattern;

/// Items unconfirmed for this many days need a human.
pub const CONFIRMATION_DAYS: f64 = 3.0;

const MS_PER_DAY: f64 = 86_400_000.0;
const MS_PER_MINUTE: i64 = 60_000;

/// `Date.UTC`: a two-digit year is 19xx and an out-of-range month or day rolls over.
fn date_utc(year: i32, month: u32, day: u32, hours: u32, minutes: u32) -> Option<i64> {
    let year = if (0..=99).contains(&year) { year + 1900 } else { year };
    let january = NaiveDate::from_ymd_opt(year, 1, 1)?;
    let first = match month {
        0 => january.checked_sub_months(Months::new(1))?,
        m => january.checked_add_months(Months::new(m - 1))?,
    };
    let date = match day {
        0 => first.checked_sub_days(Days::new(1))?,
        d => first.checked_add_days(Days::new(u64::from(d - 1)))?,
    };
    let midnight = date.and_hms_opt(0, 0, 0)?.and_utc().timestamp_millis();
    Some(midnight + i64::from(hours * 60 + minutes) * MS_PER_MINUTE)
}

/// Days since capture as a fraction: the date in the file's name, else its modification time.
pub fn age_days(file: &str, mtime_ms: Option<f64>, now_ms: i64) -> Option<f64> {
    let stamp = match pattern!(r"(\d{4})-(\d{2})-(\d{2})(?:-(\d{2})(\d{2}))?").captures(file) {
        Some(found) => {
            let part = |i: usize| found.get(i).and_then(|g| g.as_str().parse::<u32>().ok()).unwrap_or(0);
            date_utc(part(1) as i32, part(2), part(3), part(4), part(5))? as f64
        }
        None => mtime_ms?,
    };
    stamp.is_finite().then(|| ((now_ms as f64 - stamp) / MS_PER_DAY).max(0.0))
}
