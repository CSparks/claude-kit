//! The holds of the machine build budget as the hooks read them (scripts/broker/build-slot-store.mjs). Queue order,
//! budget limits and the readout belong to the build runner, which stays JavaScript.

use std::io;

use kit_base::jspath::{self, Style};
use kit_base::stat_cache::mtime_ms;
use kit_base::{jsjson, jstext};
use serde_json::{Map, Value};

use crate::js_value;
use crate::lock::{hostname, pid_alive};

pub const SLOT_PREFIX: &str = "slot-";

/// Whether a slot record's process still runs on this machine.
pub fn alive(rec: Option<&Value>) -> bool {
    let Some(rec) = rec else { return false };
    if rec.get("host").and_then(Value::as_str) != Some(hostname().as_str()) {
        return false;
    }
    match rec.get("pid").and_then(Value::as_f64) {
        Some(pid) if js_value::is_integer(pid) => pid_alive(pid as i64),
        _ => false,
    }
}

/// The record of a file, `None` when it is absent or half written.
pub fn read_rec(path: &str) -> Option<Value> {
    jsjson::parse(&String::from_utf8_lossy(&std::fs::read(path).ok()?)).ok()
}

/// How long an unreadable record may still be in its writer's hands. A writer puts the whole record down in one write of a
/// few kilobytes, which takes milliseconds; ten seconds leaves room for a writer stalled on a loaded machine between
/// creating the file and filling it, and bounds what a writer that died mid-write can hold up.
pub const HALF_WRITTEN_MS: f64 = 10_000.0;

/// Marks a hold whose record is there, fresh, and cannot be read.
pub const UNREADABLE: &str = "unreadable";

/// Whether an unreadable record file is young enough to be left alone.
pub(crate) fn still_being_written(path: &str, now_ms: i64) -> bool {
    std::fs::metadata(path).is_ok_and(|meta| (now_ms as f64 - mtime_ms(&meta)).abs() < HALF_WRITTEN_MS)
}

/// The names of a directory, in order.
pub(crate) fn names_in(dir: &str) -> io::Result<Vec<String>> {
    let mut names = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        names.push(entry?.file_name().to_string_lossy().into_owned());
    }
    names.sort();
    Ok(names)
}

/// The `slot-<ticket>` holds whose process is alive, oldest first, each `{ name, ...record }`; the others are deleted. A
/// record that cannot be read yet stays on disk and is returned as `{ name, unreadable: true }`.
pub fn live_holds(dir: &str, now_ms: i64) -> io::Result<Vec<Value>> {
    std::fs::create_dir_all(dir)?;
    let mut holds: Vec<(String, Value)> = Vec::new();
    for name in names_in(dir)?.into_iter().filter(|n| n.starts_with(SLOT_PREFIX)) {
        let path = jspath::join(Style::native(), &[dir, &name]);
        match read_rec(&path) {
            Some(Value::Object(rec)) if alive(Some(&Value::Object(rec.clone()))) => {
                let mut hold = Map::new();
                hold.insert("name".to_string(), Value::from(name));
                for (key, value) in rec {
                    hold.insert(key, value);
                }
                let ts = hold.get("ts").map_or_else(|| "undefined".to_string(), js_value::string);
                holds.push((ts, Value::Object(hold)));
            }
            None if still_being_written(&path, now_ms) => {
                let mut hold = Map::new();
                hold.insert("name".to_string(), Value::from(name));
                hold.insert(UNREADABLE.to_string(), Value::from(true));
                holds.push(("undefined".to_string(), Value::Object(hold)));
            }
            _ => {
                let _ = std::fs::remove_file(&path);
            }
        }
    }
    holds.sort_by(|a, b| jstext::cmp_utf16(&a.0, &b.0));
    Ok(holds.into_iter().map(|(_, hold)| hold).collect())
}
