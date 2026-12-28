//! The log of build coordination: one JSON line per event, one file a day, under the kit's state folder
//! (`build-log/YYYY-MM-DD.jsonl`). Lines are only appended; files older than `KEPT_DAYS` go when a new day's file starts.
//! Each record names its `kind`, so another sort of line shares the files.

use std::fs::{self, OpenOptions};
use std::io::Write;

use kit_base::jspath::{self, Style};
use kit_base::{jstext, Env};
use kit_store::questions::reap_state;
use serde_json::{json, Map, Value};

use super::command_text::label_text;
use super::iso_time::iso_string;

pub const KEPT_DAYS: i64 = 30;
pub const LOG_DIR: &str = "build-log";
pub const MS_PER_DAY: i64 = 86_400_000;
pub const SUFFIX: &str = ".jsonl";
const DAY_CHARS: usize = 10;

/// The name of the day `ms` falls on, which its file carries before `SUFFIX`.
pub fn day(ms: i64) -> String {
    iso_string(ms).chars().take(DAY_CHARS).collect()
}

/// The folder of the day files, which may not be there yet.
pub fn log_dir(env: &Env) -> Result<String, String> {
    let state = reap_state::state_dir(env).map_err(|error| format!("the state folder: {error}"))?;
    Ok(jspath::join(Style::native(), &[&state, LOG_DIR]))
}

/// Removes the day files before the oldest day kept. One that cannot be listed or removed stays for the next new day.
fn drop_old(dir: &str, now_ms: i64) {
    let oldest = day(now_ms - KEPT_DAYS * MS_PER_DAY);
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.strip_suffix(SUFFIX).is_some_and(|stem| stem.len() == DAY_CHARS && stem < oldest.as_str()) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// The build of `hold` as the line of an edit names it, its command with nothing secret in it.
pub fn build_of(hold: &Value) -> Value {
    let of = |key: &str| hold.get(key).cloned().unwrap_or(Value::Null);
    let command = hold.get("label").and_then(Value::as_str).map(|label| label_text(label, hold.get("cwd").and_then(Value::as_str).unwrap_or("")));
    json!({ "pid": of("pid"), "command": command, "cwd": of("cwd"), "started": of("ts"), "by": of("by"), "writer": of("writer"), "record": of("name") })
}

/// Appends `record` to the file of the day of `now_ms`, in one write, so lines of many writers never mix.
pub fn append(env: &Env, now_ms: i64, record: Map<String, Value>) -> Result<(), String> {
    let dir = log_dir(env)?;
    fs::create_dir_all(&dir).map_err(|error| format!("{dir}: {error}"))?;
    let file = jspath::join(Style::native(), &[&dir, &format!("{}{SUFFIX}", day(now_ms))]);
    let starts_a_day = !fs::exists(&file).unwrap_or(true);
    let line = format!("{}\n", jstext::to_json(&Value::Object(record)));
    OpenOptions::new().append(true).create(true).open(&file).and_then(|mut f| f.write_all(line.as_bytes())).map_err(|error| format!("{file}: {error}"))?;
    if starts_a_day {
        drop_old(&dir, now_ms);
    }
    Ok(())
}

#[cfg(test)]
#[path = "build_log_tests.rs"]
mod tests;
