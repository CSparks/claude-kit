//! Per-project search log (hooks/lib/search-log.mjs): one JSON line per search-shaped tool call or gate block, under
//! `~/.claude/search-log/<project-key>.jsonl` (`CLAUDE_KIT_SEARCH_LOG_DIR` overrides). Fail-open everywhere. Reading the
//! log back stays JavaScript: only the report script does it.

use std::fs::{self, OpenOptions};
use std::io::Write;

use kit_base::jspath::{dirname, join, realpath, Style};
use kit_base::jstext;
use kit_base::{Clock, Env};
use serde_json::{Map, Value};

use super::under::rest_under;

const DIR_VARIABLE: &str = "CLAUDE_KIT_SEARCH_LOG_DIR";

fn key_of(root: &str, env: &Env) -> String {
    let real = realpath(root).unwrap_or_else(|| root.to_string());
    let real = if env.is_windows() { real.to_lowercase() } else { real };
    let key = real.replace([':', '\\', '/', ' '], "-");
    let key = key.trim_start_matches('-');
    if key.is_empty() { "root".to_string() } else { key.to_string() }
}

pub fn search_log_path(root: &str, env: &Env) -> String {
    let style = Style::native();
    let dir = env.non_empty(DIR_VARIABLE).map_or_else(|| join(style, &[&env.home_dir(), ".claude", "search-log"]), str::to_string);
    join(style, &[&dir, &format!("{}.jsonl", key_of(root, env))])
}

/// A checkout under the temp dir is a test fixture: it leaves no log unless a directory is named.
fn is_temp_fixture(root: &str, env: &Env) -> bool {
    let (Some(temp), Some(root)) = (realpath(&env.temp_dir()), realpath(root)) else { return false };
    rest_under(&temp, &root).is_some_and(|rest| !rest.is_empty() && !rest.starts_with(".."))
}

/// `new Date(ms).toISOString()` for the years 0 to 9999.
fn iso_time(ms: i64) -> String {
    let (days, of_day) = (ms.div_euclid(86_400_000), ms.rem_euclid(86_400_000));
    // Civil date from a day count, with the year starting in March.
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_from_march = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_from_march + 2) / 5 + 1;
    let month = if month_from_march < 10 { month_from_march + 3 } else { month_from_march - 9 };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    let (hour, minute, second) = (of_day / 3_600_000, of_day / 60_000 % 60, of_day / 1000 % 60);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{:03}Z", of_day % 1000)
}

/// Appends `{ ts, ...row }`.
pub fn log_search(root: &str, row: &Map<String, Value>, env: &Env, clock: Clock) {
    if env.non_empty(DIR_VARIABLE).is_none() && is_temp_fixture(root, env) {
        return;
    }
    let mut line = Map::new();
    line.insert("ts".into(), iso_time(clock.now_ms).into());
    for (key, value) in row {
        line.insert(key.clone(), value.clone());
    }
    let path = search_log_path(root, env);
    // Telemetry is best-effort.
    let _ = fs::create_dir_all(dirname(Style::native(), &path)).and_then(|()| {
        let text = format!("{}\n", jstext::to_json(&Value::Object(line)));
        OpenOptions::new().append(true).create(true).open(&path)?.write_all(text.as_bytes())
    });
}
