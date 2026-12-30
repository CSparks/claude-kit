//! The plan's usage windows, `{ used_percentage: 0-100, resets_at: epoch seconds }` each, kept in one file for every session and
//! for the Herdr usage panel, which reads `~/.claude/usage-snapshot.json`.
//!
//! An idle session repeats the numbers of its last answer. So a session's numbers win when it had an answer since its last
//! status line, even when they are lower: usage can be reset inside a window. Otherwise the kept ones stay until their window
//! is over.

use std::fs;

use serde_json::{json, Map, Value};

use crate::join;

pub const FIVE_HOUR: &str = "five_hour";
pub const SEVEN_DAY: &str = "seven_day";
const SNAPSHOT: &str = "usage-snapshot.json";

fn chosen<'a>(kept: &'a Value, seen: &'a Value, is_fresh: bool, now_s: f64) -> Option<&'a Value> {
    let live = |window: &&Value| window["used_percentage"].is_number() && window["resets_at"].as_f64().is_some_and(|at| at > now_s);
    let (kept, seen) = (Some(kept).filter(live), Some(seen).filter(live));
    if is_fresh { seen.or(kept) } else { kept.or(seen) }
}

/// Keeps the newer numbers and gives them.
pub fn update(input: &Value, is_fresh: bool, home: &str, now_ms: i64) -> Value {
    let file = join(&[home, SNAPSHOT]);
    let kept: Value = fs::read_to_string(&file).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default();
    let limits = &input["rate_limits"];
    let mut next = Map::from_iter([("updated_at".to_string(), json!(now_ms / 1000))]);
    for name in [FIVE_HOUR, SEVEN_DAY] {
        if let Some(window) = chosen(&kept[name], &limits[name], is_fresh, now_ms as f64 / 1000.0) {
            next.insert(name.to_string(), json!({ "used_percentage": window["used_percentage"], "resets_at": window["resets_at"] }));
        }
    }
    let next = Value::Object(next);
    if limits[FIVE_HOUR].is_object() || limits[SEVEN_DAY].is_object() {
        let part = format!("{file}.{}.tmp", std::process::id());
        // Windows refuses while a reader has the file open; the next status line writes it.
        if fs::write(&part, next.to_string()).is_ok() && fs::rename(&part, &file).is_err() {
            let _ = fs::remove_file(&part);
        }
    }
    next
}
