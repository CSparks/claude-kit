//! An edit batch lands whole or not at all (scripts/broker/batch-refusal.mjs). The write guard's first refusal of a
//! writer leaves a short marker on the held scope; its later edits inside that scope are refused until the marker
//! lapses or the writer's wait returns free (which the build command ends, in JavaScript).

use std::fs;

use kit_base::jspath::{self, Style};
use kit_base::private_dir::write_replacing;
use kit_base::{jstext, Env};
use kit_store::tool_writes::hash_of;
use serde_json::{json, Value};

use crate::slots::build_slot_dir::slot_dir;
use crate::slots::build_slot_store::still_being_written;
use crate::slots::cargo_scope_dirs::in_scope;
use crate::slots::iso_time::iso_string;

pub const BATCH_REFUSAL_S: i64 = 30;
const MS_PER_SECOND: i64 = 1000;
const HASH_CHARS: usize = 16;

fn dir(env: &Env) -> String {
    jspath::join(Style::native(), &[&slot_dir(env), "batch-refusals"])
}

fn made_dir(env: &Env) -> Result<String, String> {
    let dir = dir(env);
    fs::create_dir_all(&dir).map_err(|e| format!("{dir}: {e}"))?;
    Ok(dir)
}

fn scope_of(record: &Value) -> Vec<&str> {
    record["scope"].as_array().map_or_else(Vec::new, |list| list.iter().filter_map(Value::as_str).collect())
}

/// The markers still standing at `now_ms`, in name order. Lapsed ones are removed, and unreadable ones once they are too
/// old to be in their writer's hands (`differences.json`).
fn live(env: &Env, now_ms: i64) -> Result<Vec<Value>, String> {
    let dir = made_dir(env)?;
    let entries = fs::read_dir(&dir).map_err(|e| format!("{dir}: {e}"))?;
    let mut names: Vec<String> = entries.flatten().map(|entry| entry.file_name().to_string_lossy().into_owned()).collect();
    names.sort_by(|a, b| jstext::cmp_utf16(a, b));
    let mut records = Vec::new();
    for name in names {
        let path = jspath::join(Style::native(), &[&dir, &name]);
        let record = fs::read(&path).ok().and_then(|bytes| serde_json::from_str::<Value>(&String::from_utf8_lossy(&bytes)).ok());
        match record {
            Some(record) if record["until"].as_f64().is_some_and(|until| until > now_ms as f64) => records.push(record),
            None if still_being_written(&path, now_ms) => {}
            _ => match fs::remove_file(&path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(format!("{path}: {e}")),
                _ => {}
            },
        }
    }
    Ok(records)
}

/// Records `writer`'s marker on `scope` and returns it; None without a writer or a scope.
pub fn note_batch_refusal(file: &str, writer: &str, scope: &[String], now_ms: i64, env: &Env) -> Result<Option<Value>, String> {
    if writer.is_empty() || scope.is_empty() {
        return Ok(None);
    }
    let dir = made_dir(env)?;
    let record = json!({
        "file": file,
        "writer": writer,
        "scope": scope,
        "ts": iso_string(now_ms),
        "until": now_ms + BATCH_REFUSAL_S * MS_PER_SECOND,
    });
    let held: Vec<&str> = scope.iter().map(String::as_str).collect();
    let digest = hash_of(format!("{writer}|{}", held.join("|")).as_bytes());
    let name = format!("{}.json", &digest[..HASH_CHARS]);
    // A temporary file renamed over the marker: a reader never sees half of one, and a link at the name is replaced.
    if !write_replacing(&dir, &name, &jstext::to_json(&record)) {
        return Err(format!("{}: not written", jspath::join(Style::native(), &[&dir, &name])));
    }
    Ok(Some(record))
}

/// `writer`'s live marker whose scope holds `file`.
pub fn refused_earlier_in_batch(file: &str, writer: &str, now_ms: i64, env: &Env) -> Result<Option<Value>, String> {
    if writer.is_empty() {
        return Ok(None);
    }
    Ok(live(env, now_ms)?.into_iter().find(|record| record["writer"].as_str() == Some(writer) && in_scope(file, &scope_of(record))))
}

#[cfg(test)]
#[path = "batch_refusal_tests.rs"]
mod tests;
