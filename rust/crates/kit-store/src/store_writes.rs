//! What the work store's verbs wrote (hooks/lib/store-record.mjs), so the check of shell calls knows a verb's write from
//! the file itself, whatever the command looked like. A record holds the file's size and time as the verb found it and
//! left it, and the hash of what it left; records chain from the file as it stood before a call to the file as it is.

use std::io::Write;
use std::time::UNIX_EPOCH;

use kit_base::{whole_write, Env};
use serde_json::{json, Value};

use crate::tool_writes::hash_of;
use crate::turn_state::TurnStore;

const FILE: &str = "store-writes.jsonl";

/// Size and time of last change, in nanoseconds; `None` for no file.
pub type Stamp = Option<(u64, u128)>;

pub fn stamp_of(path: &str) -> Stamp {
    let meta = std::fs::metadata(path).ok().filter(|meta| meta.is_file())?;
    Some((meta.len(), meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_nanos()))
}

/// The name a file is recorded under: its real folder and its name, without regard to case on Windows.
fn key(path: &str) -> String {
    let path = std::path::Path::new(path);
    let folder = path.parent().and_then(|folder| std::fs::canonicalize(folder).ok());
    let real = folder.zip(path.file_name()).map_or_else(|| path.to_path_buf(), |(folder, name)| folder.join(name));
    let text = real.to_string_lossy().replace('\\', "/");
    let text = text.strip_prefix("//?/").unwrap_or(&text);
    if cfg!(windows) { text.to_lowercase() } else { text.to_string() }
}

fn hash_at(path: &str) -> Option<String> {
    std::fs::read(path).ok().map(|bytes| hash_of(&bytes))
}

fn packed(stamp: Stamp) -> Value {
    stamp.map_or(Value::Null, |(size, time)| json!([size, time.to_string()]))
}

fn unpacked(value: &Value) -> Stamp {
    Some((value.get(0)?.as_u64()?, value.get(1)?.as_str()?.parse().ok()?))
}

/// Records that a verb took `path` from `before` to what it is now.
pub fn record_store_write(turns: &TurnStore, path: &str, before: Stamp, now_ms: i64) {
    if turns.dry_run || std::fs::create_dir_all(&turns.dir).is_err() {
        return;
    }
    let line = json!({ "p": key(path), "b": packed(before), "a": packed(stamp_of(path)), "h": hash_at(path), "t": now_ms });
    let file = std::path::Path::new(&turns.dir).join(FILE);
    // A lost record only means the change is named.
    if let Ok(mut held) = std::fs::File::options().append(true).create(true).open(file) {
        let _ = held.write_all(format!("{line}\n").as_bytes());
    }
}

/// Writes a file of the store as one of its verbs: whole, and recorded.
pub fn write_as_verb(env: &Env, path: &str, text: &str, now_ms: i64) -> std::io::Result<()> {
    let before = stamp_of(path);
    whole_write::write(path, text)?;
    record_store_write(&TurnStore::of(env), path, before, now_ms);
    Ok(())
}

/// True when the verbs' records since `since_ms` lead from `before` through `listed`, and the file still holds what the
/// last of them left. A write by anyone else breaks the chain or leaves another text.
pub fn verbs_left(turns: &TurnStore, path: &str, before: Stamp, listed: Stamp, since_ms: i64) -> bool {
    let Ok(records) = std::fs::read_to_string(std::path::Path::new(&turns.dir).join(FILE)) else { return false };
    let wanted = key(path);
    let (mut at, mut last, mut passed) = (before, None, false);
    for record in records.lines().filter_map(|line| serde_json::from_str::<Value>(line).ok()) {
        let ours = record["p"].as_str() == Some(wanted.as_str()) && record["t"].as_i64().is_some_and(|t| t >= since_ms);
        if ours && unpacked(&record["b"]) == at {
            at = unpacked(&record["a"]);
            last = Some(record["h"].as_str().map(str::to_string));
            passed |= at == listed;
        }
    }
    passed && last.is_some_and(|hash| hash == hash_at(path))
}
