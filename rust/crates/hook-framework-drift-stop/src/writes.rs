//! The files a session wrote with an Edit or Write tool, from its transcript and its subagents'
//! (hooks/lib/framework-drift/session-writes.mjs). The whole session counts, so each file is read once and then only for
//! what was appended.

use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use kit_base::iso_time::date_parse;
use kit_base::jspath::{self, Style};
use serde_json::Value;

const WRITE_TOOLS: [&str; 4] = ["Edit", "Write", "MultiEdit", "NotebookEdit"];
const MOST_FILES: usize = 4096;

/// The latest write of a path: no time when any write of it carried none, no text when the record does not say.
#[derive(Clone, Debug, Default)]
pub struct Written {
    pub at_ms: Option<i64>,
    pub text: Arc<str>,
}

pub type Writes = HashMap<String, Written>;

/// The form a path is compared in: absolute, forward slashes, lower case.
pub fn normal_path(path: &str) -> String {
    jspath::resolve(Style::native(), "", &[path]).replace('\\', "/").to_lowercase()
}

fn take(into: &mut Writes, path: String, write: Written) {
    let Some(held) = into.get_mut(&path) else {
        into.insert(path, write);
        return;
    };
    match (held.at_ms, write.at_ms) {
        (Some(before), Some(now)) => {
            if now >= before {
                *held = write;
            }
        }
        _ => *held = Written::default(),
    }
}

fn line_writes(line: &str, into: &mut Writes) {
    if !line.contains("\"file_path\"") && !line.contains("\"notebook_path\"") {
        return;
    }
    let Ok(entry) = serde_json::from_str::<Value>(line) else { return };
    if entry["type"] != "assistant" {
        return;
    }
    for block in entry["message"]["content"].as_array().into_iter().flatten() {
        if block["type"] != "tool_use" || !block["name"].as_str().is_some_and(|name| WRITE_TOOLS.contains(&name)) {
            continue;
        }
        let input = &block["input"];
        let Some(path) = input["file_path"].as_str().or_else(|| input["notebook_path"].as_str()).filter(|p| !p.is_empty()) else { continue };
        let last_edit = input["edits"].as_array().and_then(|edits| edits.last()).map(|edit| &edit["new_string"]);
        let text = input["content"].as_str().or_else(|| input["new_string"].as_str()).or_else(|| last_edit.and_then(Value::as_str));
        let at_ms = entry["timestamp"].as_str().and_then(|at| date_parse(at, 0));
        take(into, normal_path(path), Written { at_ms, text: text.unwrap_or("").into() });
    }
}

#[derive(Default)]
struct Kept {
    /// Just after the last whole line read.
    offset: u64,
    writes: Arc<Writes>,
}

fn file_writes(file: &str) -> Arc<Writes> {
    static KEPT: LazyLock<Mutex<HashMap<String, Kept>>> = LazyLock::new(Mutex::default);
    let lock = || KEPT.lock().unwrap_or_else(PoisonError::into_inner);
    let Ok(mut open) = File::open(file) else { return Arc::default() };
    let length = open.metadata().map_or(0, |meta| meta.len());
    let mut kept = lock().get(file).map(|k| Kept { offset: k.offset, writes: k.writes.clone() }).unwrap_or_default();
    if length < kept.offset {
        kept = Kept::default();
    }
    let mut new = Vec::new();
    if length == kept.offset || open.seek(SeekFrom::Start(kept.offset)).is_err() || open.read_to_end(&mut new).is_err() {
        return kept.writes;
    }
    let whole = new.iter().rposition(|&b| b == b'\n').map_or(0, |last| last + 1);
    if whole > 0 {
        let writes = Arc::make_mut(&mut kept.writes);
        for line in String::from_utf8_lossy(&new[..whole]).split('\n') {
            line_writes(line, writes);
        }
        kept.offset += whole as u64;
        let mut all = lock();
        if all.len() >= MOST_FILES {
            all.clear();
        }
        all.insert(file.to_string(), Kept { offset: kept.offset, writes: kept.writes.clone() });
    }
    kept.writes
}

/// Empty when nothing can be read.
pub fn session_writes(transcript: &str) -> Writes {
    let subagents = jspath::join(Style::native(), &[transcript.strip_suffix(".jsonl").unwrap_or(transcript), "subagents"]);
    let mut files = vec![transcript.to_string()];
    if let Ok(entries) = std::fs::read_dir(&subagents) {
        let names = entries.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.ends_with(".jsonl"));
        files.extend(names.map(|name| jspath::join(Style::native(), &[&subagents, &name])));
    }
    let mut latest = Writes::new();
    for file in files {
        for (path, write) in file_writes(&file).iter() {
            take(&mut latest, path.clone(), write.clone());
        }
    }
    latest
}
