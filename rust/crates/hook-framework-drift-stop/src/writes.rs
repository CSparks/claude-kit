//! The files a session wrote with an Edit or Write tool, from its transcript and its subagents'
//! (hooks/lib/framework-drift/session-writes.mjs). The whole session counts, so each file is read once and then only for
//! what was appended.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs::File;
use std::hash::{DefaultHasher, Hash, Hasher};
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

/// The text an `Edit` of one place took out and put in, as hashes: a pair that reads back the other way undoes it.
type Swap = (u64, u64);

fn swap_of(name: &str, input: &Value) -> Option<Swap> {
    let hash = |key: &str| {
        let mut hasher = DefaultHasher::new();
        input[key].as_str().map(|text| {
            text.hash(&mut hasher);
            hasher.finish()
        })
    };
    let one_place = name == "Edit" && input["replace_all"] != true;
    one_place.then(|| Some((hash("old_string")?, hash("new_string")?))).flatten()
}

/// One write as its record says it: what was put there and what it replaced, "" where it does not say.
struct Put {
    path: String,
    text: String,
    replaced: String,
    swap: Option<Swap>,
}

/// Each write of a transcript line.
fn writes_of(line: &str) -> (Option<i64>, Vec<Put>) {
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
            let swap = swap_of(block["name"].as_str().unwrap_or(""), input);
            let replaced = input["old_string"].as_str().unwrap_or("").to_string();
            found.push(Put { path: file, text: text.unwrap_or("").to_string(), replaced, swap });
        }
    }
    (entry["timestamp"].as_str().and_then(|at| date_parse(at, 0)), found)
}

impl Written {
    fn put(&self, path: &str) -> Option<Put> {
        let (file, offset) = self.record.as_ref()?;
        let mut open = File::open(&**file).ok()?;
        open.seek(SeekFrom::Start(*offset)).ok()?;
        let mut line = Vec::new();
        BufReader::new(open).read_until(b'\n', &mut line).ok()?;
        let (_, writes) = writes_of(&String::from_utf8_lossy(&line));
        writes.into_iter().rev().find(|put| put.path == path)
    }

    /// What the write put in `path` (its normal form), "" when that cannot be read.
    pub fn text(&self, path: &str) -> String {
        self.put(path).map(|put| put.text).unwrap_or_default()
    }

    /// The lines the write added to `path`: those of its text that what it replaced does not hold. Blank ones say nothing.
    pub fn added(&self, path: &str) -> Vec<String> {
        let Some(put) = self.put(path) else { return Vec::new() };
        let before: HashSet<&str> = put.replaced.lines().collect();
        put.text.lines().filter(|line| !line.trim().is_empty() && !before.contains(line)).map(str::to_string).collect()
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

/// One write of a path, and what the path held before it.
#[derive(Clone)]
struct Step {
    swap: Option<Swap>,
    before: Option<Written>,
}

/// The writes of one transcript that still stand, and the steps that led to them.
#[derive(Clone, Default)]
struct Ledger {
    standing: Writes,
    steps: HashMap<String, Vec<Step>>,
}

impl Ledger {
    /// An edit that undoes the path's last one leaves it as if neither was made: a writer who took its own line out
    /// again changed nothing.
    fn note(&mut self, path: String, swap: Option<Swap>, write: Written) {
        let steps = self.steps.entry(path.clone()).or_default();
        let undone = swap.zip(steps.last().and_then(|step| step.swap)).is_some_and(|(now, last)| now == (last.1, last.0));
        if !undone {
            steps.push(Step { swap, before: self.standing.get(&path).cloned() });
            take(&mut self.standing, path, write);
            return;
        }
        match steps.pop().and_then(|step| step.before) {
            Some(before) => self.standing.insert(path, before),
            None => self.standing.remove(&path),
        };
    }
}

/// How far a file was read, and the writes found up to there.
type Kept = (Tail, Arc<Ledger>);

fn file_writes(file: &str) -> Arc<Ledger> {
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
        for Put { path, text, swap, .. } in written {
            let record = (!text.is_empty()).then(|| (name.clone(), offset));
            found.note(path, swap, Written { at_ms, record, ..Written::default() });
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
            assert!(writes_of(&line(path)).1.is_empty(), "{path}");
        }
        assert_eq!(writes_of(&line(&format!("{DRIVE}/a/one.rs"))).1.len(), 1);
    }

    #[test]
    fn a_transcript_rewritten_longer_is_read_from_its_start() {
        let temp = TempDir::new("drift-writes");
        let [one, two, three] = ["one", "two", "three"].map(|name| format!("{DRIVE}/a/{name}.rs"));
        let file = temp.write("t.jsonl", &line(&one));
        let written = |name: &str| file_writes(&file).standing.contains_key(&normal_path(name));
        assert!(written(&one));
        temp.write("t.jsonl", &(line(&two) + &line(&three)));
        assert!(written(&two) && written(&three) && !written(&one));
    }

    fn swap(path: &str, old: &str, new: &str) -> String {
        format!("{{\"type\":\"assistant\",\"message\":{{\"content\":[{{\"type\":\"tool_use\",\"name\":\"Edit\",\"input\":{{\"file_path\":\"{path}\",\"old_string\":\"{old}\",\"new_string\":\"{new}\"}}}}]}}}}\n")
    }

    #[test]
    fn an_edit_taken_back_leaves_no_write_and_an_earlier_one_stands() {
        let temp = TempDir::new("drift-taken-back");
        let [undone, kept] = ["undone", "kept"].map(|name| format!("{DRIVE}/a/{name}.rs"));
        let text = swap(&undone, "a", "ab") + &swap(&kept, "x", "y") + &swap(&kept, "c", "cd") + &swap(&undone, "ab", "a") + &swap(&kept, "cd", "c");
        let file = temp.write("t.jsonl", &text);
        let standing = &file_writes(&file).standing;
        assert!(!standing.contains_key(&normal_path(&undone)));
        assert!(standing.contains_key(&normal_path(&kept)));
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
        for (path, write) in file_writes(file).standing.iter() {
            writers.entry(path.clone()).or_default().insert(writer.to_string());
            take(&mut latest, path.clone(), write.clone());
        }
    }
    for (path, write) in &mut latest {
        write.writers = writers.remove(path).unwrap_or_default();
    }
    latest
}
