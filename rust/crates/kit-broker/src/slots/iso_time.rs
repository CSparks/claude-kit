//! `toISOString` and `Date.parse` for the records of the slot folder, which carry `…Z` or `±hh:mm` stamps.

const MS_PER_DAY: i64 = 86_400_000;

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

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

/// `new Date(ms).toISOString()` for the years 0000 to 9999.
pub fn iso_string(ms: i64) -> String {
    let (year, month, day) = civil_from_days(ms.div_euclid(MS_PER_DAY));
    let t = ms.rem_euclid(MS_PER_DAY);
    let (h, m, s, milli) = (t / 3_600_000, t / 60_000 % 60, t / 1000 % 60, t % 1000);
    format!("{year:04}-{month:02}-{day:02}T{h:02}:{m:02}:{s:02}.{milli:03}Z")
}

fn digits(text: &str, from: usize, len: usize) -> Option<i64> {
    let part = text.get(from..from + len)?;
    part.bytes().all(|b| b.is_ascii_digit()).then(|| part.parse().ok()).flatten()
}

/// `Date.parse` of `YYYY-MM-DDTHH:MM[:SS[.fff]]` with `Z` or an offset; `None` for any other text.
pub fn date_parse(text: &str) -> Option<i64> {
    let (year, month, day) = (digits(text, 0, 4)?, digits(text, 5, 2)?, digits(text, 8, 2)?);
    let marks = |at: usize, c: u8| text.as_bytes().get(at) == Some(&c);
    if !(marks(4, b'-') && marks(7, b'-') && marks(10, b'T') && marks(13, b':')) || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let (hour, minute) = (digits(text, 11, 2)?, digits(text, 14, 2)?);
    let mut at = 16;
    let (mut second, mut milli) = (0, 0);
    if marks(at, b':') {
        second = digits(text, at + 1, 2)?;
        at += 3;
        if marks(at, b'.') {
            let fraction: String = text.get(at + 1..)?.chars().take_while(char::is_ascii_digit).collect();
            if fraction.is_empty() {
                return None;
            }
            milli = format!("{fraction:0<3}").get(..3)?.parse().ok()?;
            at += 1 + fraction.len();
        }
    }
    let zone = text.get(at..)?;
    let offset = if zone == "Z" {
        0
    } else {
        let sign = match zone.as_bytes().first() {
            Some(b'+') => 1,
            Some(b'-') => -1,
            _ => return None,
        };
        if zone.len() != 6 || zone.as_bytes()[3] != b':' {
            return None;
        }
        sign * (digits(zone, 1, 2)? * 60 + digits(zone, 4, 2)?)
    };
    if hour > 24 || minute > 59 || second > 59 {
        return None;
    }
    let of_day = (hour * 3600 + (minute - offset) * 60 + second) * 1000 + milli;
    Some(days_from_civil(year, month, day) * MS_PER_DAY + of_day)
}
