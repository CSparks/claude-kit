//! `q recent [Nd] [scope]`: what happened in the last days, read from the dated events of the items (scripts/q-recent.mjs).
//! The counts are whole where a list is cut.

use kit_base::iso_time::iso_string;
use kit_base::time::MS_PER_DAY;
use kit_store::cache::select::Record;
use kit_store::js::number;
use serde_json::{Map, Value};

use super::Asked;
use crate::Stop;

const DAYS: i64 = 7;
const MOST_DAYS: i64 = 90;
const MOST_DAY_DIGITS: usize = 3;
/// Rows of a long list when no limit is given.
const SHOWN: usize = 15;
const DATE_UNITS: usize = 10;

struct Window {
    days: i64,
    scope: String,
    /// `None` when the caller gave none; 0 keeps every row.
    limit: Option<usize>,
}

fn days(word: &str) -> Option<i64> {
    let digits = word.strip_suffix('d').unwrap_or(word);
    let is_count = (1..=MOST_DAY_DIGITS).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit());
    is_count.then(|| digits.parse().unwrap_or(DAYS).clamp(1, MOST_DAYS))
}

fn read(asked: &Asked) -> Result<Window, Stop> {
    let (mut window, mut scope) = (Window { days: DAYS, scope: String::new(), limit: None }, None);
    let mut args = asked.args.iter();
    while let Some(arg) = args.next() {
        if arg == "--limit" {
            let most = args.next().map_or(f64::NAN, |text| number(text));
            // What counts from the end or by halves is no limit anyone means; the JavaScript cuts by it all the same.
            if most < 0.0 || most.fract() > 0.0 {
                return Err(Stop::HandOver);
            }
            window.limit = Some(if most.is_finite() { most as usize } else { 0 });
        } else if let Some(count) = days(arg) {
            window.days = count;
        } else {
            scope = Some(arg.as_str());
        }
    }
    window.scope = asked.scope(scope);
    Ok(window)
}

fn cut(rows: Vec<Record>, name: &str, most: usize) -> Value {
    let more = if most == 0 { 0 } else { rows.len().saturating_sub(most) };
    let shown = rows.len() - more;
    let rest = (more > 0).then(|| Value::from(format!("… +{more} more {name}")));
    Value::Array(rows.into_iter().take(shown).map(Value::Object).chain(rest).collect())
}

pub fn recent(asked: &Asked, now_ms: i64) -> Result<Value, Stop> {
    let Window { days, scope, limit } = read(asked)?;
    let since: String = iso_string(now_ms - days * MS_PER_DAY).chars().take(DATE_UNITS).collect();
    let find = |columns: &str, holds: &str, end: &str| {
        let only = if scope.is_empty() { "" } else { " AND i.scope = ?" };
        let sql = format!("SELECT {columns} FROM history h JOIN items i ON i.id = h.item_id WHERE {holds}{only} {end}ORDER BY h.ts DESC");
        let params: Vec<&str> = [since.as_str(), scope.as_str()].into_iter().filter(|param| !param.is_empty()).collect();
        asked.select(&sql, &params)
    };
    let decisions = find("i.id, substr(h.ts, 1, 10) AS d, i.title", "h.event = 'created' AND h.ts >= ? AND i.store = 'decisions'", "")?;
    let fixed = find("i.id, substr(h.ts, 1, 10) AS d, h.detail", "h.event = 'fixed' AND h.ts >= ?", "")?;
    let moved = find("i.id, h.detail, i.title", "h.event = 'status' AND h.ts >= ?", "GROUP BY i.id HAVING h.ts = MAX(h.ts) ")?;
    let created = find("i.id, i.type, i.title", "h.event = 'created' AND h.ts >= ? AND i.store <> 'decisions'", "")?;
    let of = if scope.is_empty() { String::new() } else { format!(", {scope}") };
    let (moves, births) = (moved.len(), created.len());
    Ok(Value::Object(Map::from_iter([
        ("window".to_string(), Value::from(format!("{since} → now ({days}d{of})"))),
        ("decisions".to_string(), cut(decisions, "decisions", limit.unwrap_or(0))),
        ("fixed".to_string(), cut(fixed, "fixed", limit.unwrap_or(0))),
        (format!("moved ({moves})"), cut(moved, "moves", limit.unwrap_or(SHOWN))),
        (format!("created ({births})"), cut(created, "created", limit.unwrap_or(SHOWN))),
    ])))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_count_of_days_is_no_scope() {
        assert_eq!(["7", "3d", "0", "365d", "1234", "d", "KIT", "3x"].map(days), [Some(7), Some(3), Some(1), Some(MOST_DAYS), None, None, None, None]);
    }
}
