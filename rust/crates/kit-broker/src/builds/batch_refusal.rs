//! An edit batch lands whole or not at all (scripts/broker/batch-refusal.mjs). The write guard's first refusal of a
//! writer leaves a short marker on the held scope; its later edits inside that scope are refused until the marker
//! lapses, the writer's wait returns free (which the build command ends, in JavaScript), or the batch's first refused
//! edit is sent again, which starts the batch over (KIT-T2466).

use std::fs;

use kit_base::jspath::{self, Style};
use kit_base::private_dir::write_replacing;
use kit_base::{jstext, Env};
use kit_store::tool_writes::hash_of;
use serde_json::{json, Map, Value};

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

/// How long the refusal of a message's edit is kept for the rest of that message.
const MESSAGE_REFUSAL_S: i64 = 3600;

fn made_dir(dir: String) -> Result<String, String> {
    fs::create_dir_all(&dir).map_err(|e| format!("{dir}: {e}"))?;
    Ok(dir)
}

fn scope_of(record: &Value) -> Vec<&str> {
    record["scope"].as_array().map_or_else(Vec::new, |list| list.iter().filter_map(Value::as_str).collect())
}

/// The markers still standing at `now_ms`, in name order. Lapsed ones are removed, and unreadable ones once they are too
/// old to be in their writer's hands (`differences.json`).
fn live(env: &Env, now_ms: i64) -> Result<Vec<Value>, String> {
    live_in(made_dir(dir(env))?, now_ms)
}

fn live_in(dir: String, now_ms: i64) -> Result<Vec<Value>, String> {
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

/// What names an edit: a hash of its file and text; empty without text.
pub fn edit_key(input: &Map<String, Value>) -> String {
    let field = |name: &str| input.get(name).cloned().unwrap_or(Value::Null);
    if ["new_string", "content", "edits"].iter().all(|name| field(name).is_null()) {
        return String::new();
    }
    let file = input.get("file_path").cloned().unwrap_or_else(|| Value::from(""));
    let every = input.get("replace_all") == Some(&Value::Bool(true));
    let named = json!([file, field("old_string"), field("new_string"), every, field("content"), field("edits")]);
    hash_of(jstext::to_json(&named).as_bytes())[..HASH_CHARS].to_string()
}

fn of_writer(writer: &str, now_ms: i64, env: &Env) -> Result<Vec<Value>, String> {
    Ok(live(env, now_ms)?.into_iter().filter(|record| record["writer"].as_str() == Some(writer)).collect())
}

/// True when `edit` is the first refused edit of `writer`'s batch: sent again it starts the batch over, so its markers end.
pub fn batch_starts_over(writer: &str, edit: &str, now_ms: i64, env: &Env) -> Result<bool, String> {
    if writer.is_empty() || edit.is_empty() || !of_writer(writer, now_ms, env)?.iter().any(|record| record["edit"].as_str() == Some(edit)) {
        return Ok(false);
    }
    let dir = dir(env);
    for entry in fs::read_dir(&dir).map_err(|e| format!("{dir}: {e}"))?.flatten() {
        let path = entry.path();
        let marker = fs::read(&path).ok().and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok());
        if marker.is_some_and(|record| record["writer"].as_str() == Some(writer)) {
            match fs::remove_file(&path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(format!("{}: {e}", path.display())),
                _ => {}
            }
        }
    }
    Ok(true)
}

/// Records `writer`'s marker on `scope` and returns it; None without a writer or a scope. `edit` is the refused edit's
/// `edit_key`; while a marker of the writer stands, the new one keeps the edit that marker names.
pub fn note_batch_refusal(file: &str, writer: &str, scope: &[String], edit: &str, now_ms: i64, env: &Env) -> Result<Option<Value>, String> {
    if writer.is_empty() || scope.is_empty() {
        return Ok(None);
    }
    let dir = made_dir(dir(env))?;
    let standing = of_writer(writer, now_ms, env)?;
    let first = standing.first().map_or(edit, |record| record["edit"].as_str().unwrap_or(""));
    let record = json!({
        "file": file,
        "writer": writer,
        "scope": scope,
        "edit": first,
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

fn message_dir(env: &Env) -> String {
    jspath::join(Style::native(), &[&slot_dir(env), "message-refusals"])
}

/// Records that an edit of `file` sent by `writer`'s message `message` was refused: that message's later edits inside
/// `scope` are refused with it, however long it takes to send them (KIT-T2564).
pub fn note_message_refusal(file: &str, writer: &str, message: &str, scope: &[String], now_ms: i64, env: &Env) -> Result<(), String> {
    if writer.is_empty() || message.is_empty() || scope.is_empty() {
        return Ok(());
    }
    let dir = made_dir(message_dir(env))?;
    let record = json!({ "file": file, "writer": writer, "message": message, "scope": scope, "ts": iso_string(now_ms), "until": now_ms + MESSAGE_REFUSAL_S * MS_PER_SECOND });
    let digest = hash_of(format!("{writer}|{message}|{}", scope.join("|")).as_bytes());
    let name = format!("{}.json", &digest[..HASH_CHARS]);
    if !write_replacing(&dir, &name, &jstext::to_json(&record)) {
        return Err(format!("{}: not written", jspath::join(Style::native(), &[&dir, &name])));
    }
    Ok(())
}

/// The refusal that covers this edit of `file`: one of the message that sends it, which `message` is asked for only
/// when `writer` has a refusal whose scope holds the file.
pub fn refused_in_message(file: &str, writer: &str, message: impl FnOnce() -> Option<String>, now_ms: i64, env: &Env) -> Result<Option<Value>, String> {
    let dir = message_dir(env);
    if writer.is_empty() || !std::path::Path::new(&dir).is_dir() {
        return Ok(None);
    }
    let covering: Vec<Value> = live_in(dir, now_ms)?.into_iter().filter(|record| record["writer"].as_str() == Some(writer) && in_scope(file, &scope_of(record))).collect();
    if covering.is_empty() {
        return Ok(None);
    }
    let sent_by = message();
    Ok(covering.into_iter().find(|record| record["message"].as_str() == sent_by.as_deref()))
}

#[cfg(test)]
#[path = "batch_refusal_tests.rs"]
mod tests;
