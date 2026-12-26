//! The files a session wrote with an Edit or Write tool, from its transcript and its subagents'
//! (hooks/lib/framework-drift/session-writes.mjs). The whole session counts, so each file is read once and then only for
//! what was appended.

use std::collections::{BTreeSet, HashMap};
use std::fs::File;
use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use hook_session_rules::orphan_verify::Tail;
use kit_base::iso_time::date_parse;
use kit_base::jspath::{self, Style};
use kit_base::local_path::is_local;
use serde_json::Value;

const WRITE_TOOLS: [&str; 4] = ["Edit", "Write", "MultiEdit", "NotebookEdit"];
const MOST_FILES: usize = 4096;

/// The latest write of a path: no time when any write of it carried none. Its text stays in the transcript, at the line
/// that records it.
#[derive(Clone, Debug, Default)]
pub struct Written {
    pub at_ms: Option<i64>,
    record: Option<(Arc<str>, u64)>,
    /// Every agent that wrote the path, [`MAIN_THREAD`] for the session's own thread.
    pub writers: BTreeSet<String>,
}

pub type Writes = HashMap<String, Written>;

pub const MAIN_THREAD: &str = "";

/// The form a path is compared in: absolute, forward slashes, lower case.
pub fn normal_path(path: &str) -> String {
    jspath::resolve(Style::native(), "", &[path]).replace('\\', "/").to_lowercase()
}

/// Each written path of a transcript line with what was put there, "" when the record does not say.
fn writes_of(line: &str) -> (Option<i64>, Vec<(String, String)>) {
    let none = (None, Vec::new());
    if !line.contains("\"file_path\"") && !line.contains("\"notebook_path\"") {
        return none;
    }
    let Ok(entry) = serde_json::from_str::<Value>(line) else { return none };
    if entry["type"] != "assistant" {
        return none;
    }
    let mut found = Vec::new();
    for block in entry["message"]["content"].as_array().into_iter().flatten() {
        if block["type"] != "tool_use" || !block["name"].as_str().is_some_and(|name| WRITE_TOOLS.contains(&name)) {
            continue;
        }
        let input = &block["input"];
        let Some(path) = input["file_path"].as_str().or_else(|| input["notebook_path"].as_str()).filter(|p| !p.is_empty()) else { continue };
        let last_edit = input["edits"].as_array().and_then(|edits| edits.last()).map(|edit| &edit["new_string"]);
        let text = input["content"].as_str().or_else(|| input["new_string"].as_str()).or_else(|| last_edit.and_then(Value::as_str));
        // A path on another host is never looked at: asking about it would contact that host.
        let file = normal_path(path);
        if is_local(&file, Style::native()) {
            found.push((file, text.unwrap_or("").to_string()));
        }
    }
    (entry["timestamp"].as_str().and_then(|at| date_parse(at, 0)), found)
}

impl Written {
    /// What the write put in `path` (its normal form), "" when that cannot be read.
    pub fn text(&self, path: &str) -> String {
        let read = || {
            let (file, offset) = self.record.as_ref()?;
            let mut open = File::open(&**file).ok()?;
            open.seek(SeekFrom::Start(*offset)).ok()?;
            let mut line = Vec::new();
            BufReader::new(open).read_until(b'\n', &mut line).ok()?;
            let (_, writes) = writes_of(&String::from_utf8_lossy(&line));
            writes.into_iter().rev().find(|(written, _)| written == path).map(|(_, text)| text)
        };
        read().unwrap_or_default()
    }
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

/// How far a file was read, and the writes found up to there.
type Kept = (Tail, Arc<Writes>);

fn file_writes(file: &str) -> Arc<Writes> {
    static KEPT: LazyLock<Mutex<HashMap<String, Kept>>> = LazyLock::new(Mutex::default);
    let lock = || KEPT.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut tail, mut writes) = lock().get(file).cloned().unwrap_or_default();
    let Ok(added) = tail.read(file) else { return Arc::default() };
    if added.started_over {
        writes = Arc::default();
    }
    if added.bytes.is_empty() && !added.started_over {
        return writes;
    }
    let found = Arc::make_mut(&mut writes);
    let name: Arc<str> = file.into();
    let mut offset = added.from;
    for line in added.bytes.split_inclusive(|&b| b == b'\n') {
        let (at_ms, written) = writes_of(&String::from_utf8_lossy(line));
        for (path, text) in written {
            let record = (!text.is_empty()).then(|| (name.clone(), offset));
            take(found, path, Written { at_ms, record, ..Written::default() });
        }
        offset += line.len() as u64;
    }
    let mut all = lock();
    if all.len() >= MOST_FILES {
        all.clear();
    }
    all.insert(file.to_string(), (tail, writes.clone()));
    writes
}

#[cfg(test)]
mod tests {
    use super::*;
    use hook_core::testing::TempDir;

    fn line(path: &str) -> String {
        format!("{{\"type\":\"assistant\",\"message\":{{\"content\":[{{\"type\":\"tool_use\",\"name\":\"Write\",\"input\":{{\"file_path\":\"{path}\",\"content\":\"x\"}}}}]}}}}\n")
    }

    /// An absolute path on this machine starts here.
    const DRIVE: &str = if cfg!(windows) { "D:" } else { "" };

    /// Looking at such a path would make Windows contact the host.
    #[test]
    fn a_network_path_is_no_written_file() {
        for path in ["//host/share/x.rs", "\\\\\\\\host\\\\share\\\\x.rs"] {
            assert_eq!(writes_of(&line(path)).1, Vec::<(String, String)>::new(), "{path}");
        }
        assert_eq!(writes_of(&line(&format!("{DRIVE}/a/one.rs"))).1.len(), 1);
    }

    #[test]
    fn a_transcript_rewritten_longer_is_read_from_its_start() {
        let temp = TempDir::new("drift-writes");
        let [one, two, three] = ["one", "two", "three"].map(|name| format!("{DRIVE}/a/{name}.rs"));
        let file = temp.write("t.jsonl", &line(&one));
        let written = |name: &str| file_writes(&file).contains_key(&normal_path(name));
        assert!(written(&one));
        temp.write("t.jsonl", &(line(&two) + &line(&three)));
        assert!(written(&two) && written(&three) && !written(&one));
    }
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
    let mut writers: HashMap<String, BTreeSet<String>> = HashMap::new();
    for (at, file) in files.iter().enumerate() {
        // The first file is the session's own; each other is `agent-<id>.jsonl`.
        let name = file.rsplit(['/', '\\']).next().unwrap_or("");
        let agent = name.strip_prefix("agent-").and_then(|n| n.strip_suffix(".jsonl"));
        let writer = if at == 0 { MAIN_THREAD } else { agent.unwrap_or(MAIN_THREAD) };
        for (path, write) in file_writes(file).iter() {
            writers.entry(path.clone()).or_default().insert(writer.to_string());
            take(&mut latest, path.clone(), write.clone());
        }
    }
    for (path, write) in &mut latest {
        write.writers = writers.remove(path).unwrap_or_default();
    }
    latest
}
