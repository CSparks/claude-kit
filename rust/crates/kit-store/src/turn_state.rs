//! Per-repo turn state in the temp directory (hooks/lib/turn-state.mjs): a JSON file per `(repo, slot)`, and append-only
//! JSON-lines record slots, where concurrent writers each add a line. Every read fails open; every write is best-effort.

use std::fs::{self, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};

use kit_base::gate_dry_flag::is_gate_dry_run;
use kit_base::jspath::{self, Style};
use kit_base::private_dir::user_id;
use kit_base::{jstext, Env};
use serde_json::Value;

const STATE_ENV: &str = "CLAUDE_KIT_TURN_STATE";
/// The first span read from a ledger's end.
const TAIL_BYTES: u64 = 1024 * 1024;

fn join(parts: &[&str]) -> String {
    jspath::join(Style::native(), parts)
}

/// `CLAUDE_KIT_TURN_STATE`, else `<temp>/claude-kit-turnstate[-<uid>]`; `uid` is None on Windows.
pub fn state_dir(env: &Env, uid: Option<u32>) -> String {
    match env.non_empty(STATE_ENV) {
        Some(dir) => dir.to_string(),
        None => {
            let suffix = uid.map_or(String::new(), |u| format!("-{u}"));
            join(&[&env.temp_dir(), &format!("claude-kit-turnstate{suffix}")])
        }
    }
}

fn repo_key(root: &str) -> String {
    let key: String = root.chars().map(|c| if matches!(c, ':' | '\\' | '/' | ' ') { '-' } else { c }).collect();
    match key.trim_start_matches('-') {
        "" => "root".to_string(),
        trimmed => trimmed.to_string(),
    }
}

/// The state holds session ids and file names: a new file or folder is private to the user.
pub(crate) fn open_private(options: &mut OpenOptions) -> &mut OpenOptions {
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(options, 0o600);
    options
}

fn create_private_dir(dir: &str) -> std::io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(dir)
}

fn owned_by(meta: &fs::Metadata, uid: Option<u32>) -> bool {
    #[cfg(unix)]
    return uid.is_none_or(|u| std::os::unix::fs::MetadataExt::uid(meta) == u);
    #[cfg(not(unix))]
    {
        let _ = (meta, uid);
        true
    }
}

fn read_json(path: &str) -> Option<Value> {
    let bytes = fs::read(path).ok()?;
    serde_json::from_str::<Value>(&String::from_utf8_lossy(&bytes)).ok().filter(|v| !v.is_null())
}

fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

#[derive(Clone, Debug)]
pub struct TurnStore {
    pub dir: String,
    pub uid: Option<u32>,
    /// A gate dry run reads the state and writes none of it.
    pub dry_run: bool,
}

impl TurnStore {
    /// The turn state of the user who runs this process.
    pub fn of(env: &Env) -> TurnStore {
        let uid = user_id();
        TurnStore { dir: state_dir(env, uid), uid, dry_run: is_gate_dry_run(env) }
    }

    /// The state directory only when it is a real directory (never a link) its user owns.
    pub fn private_dir(&self, create: bool) -> Option<String> {
        if create {
            create_private_dir(&self.dir).ok()?;
        }
        let meta = fs::symlink_metadata(&self.dir).ok()?;
        (meta.is_dir() && owned_by(&meta, self.uid)).then(|| self.dir.clone())
    }

    fn state_path(&self, create: bool, root: &str, slot: &str) -> Option<String> {
        let key = repo_key(root);
        let name = if slot.is_empty() { format!("{key}.json") } else { format!("{key}.{slot}.json") };
        self.private_dir(create).map(|dir| join(&[&dir, &name]))
    }

    pub(crate) fn records_path(&self, create: bool, root: &str, slot: &str) -> Option<String> {
        self.private_dir(create).map(|dir| join(&[&dir, &format!("{}.{slot}.jsonl", repo_key(root))]))
    }

    /// The file names of the state directory, sorted as Node's `readdirSync` lists them.
    fn names(&self) -> Vec<String> {
        let Some(entries) = self.private_dir(false).and_then(|dir| fs::read_dir(dir).ok()) else {
            return Vec::new();
        };
        let mut names: Vec<String> = entries.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        names
    }

    pub fn append_record(&self, root: &str, slot: &str, record: &Value) {
        if self.dry_run {
            return;
        }
        let Some(path) = self.records_path(true, root, slot) else {
            return;
        };
        // One write call per line, so concurrent appenders never interleave. A failure never breaks a hook.
        let line = format!("{}\n", jstext::to_json(record));
        let _ = open_private(OpenOptions::new().append(true).create(true)).open(path).and_then(|mut f| f.write_all(line.as_bytes()));
    }

    /// The records of a record slot, oldest first; a torn or unreadable line is skipped.
    pub fn read_records(&self, root: &str, slot: &str) -> Vec<Value> {
        self.read_records_containing(root, slot, "")
    }

    /// [`TurnStore::read_records`] of the lines that hold `needle`: a ledger runs to megabytes, and parsing is its cost.
    pub fn read_records_containing(&self, root: &str, slot: &str, needle: &str) -> Vec<Value> {
        let Some(bytes) = self.records_path(false, root, slot).and_then(|p| fs::read(p).ok()) else {
            return Vec::new();
        };
        String::from_utf8_lossy(&bytes).split('\n').filter(|line| line.contains(needle)).filter_map(|line| serde_json::from_str(line).ok()).collect()
    }

    /// The records of the last `most` lines, oldest first, the earlier ones left unparsed.
    pub fn read_last_records(&self, root: &str, slot: &str, most: usize) -> Vec<Value> {
        let Some(mut file) = self.records_path(false, root, slot).and_then(|p| fs::File::open(p).ok()) else {
            return Vec::new();
        };
        let length = file.metadata().map_or(0, |meta| meta.len());
        // A ledger runs to megabytes, so its end is read, and more of it only while that holds too few lines.
        let mut span = TAIL_BYTES;
        loop {
            let from = length.saturating_sub(span);
            let mut bytes = Vec::new();
            if file.seek(SeekFrom::Start(from)).and_then(|_| file.read_to_end(&mut bytes)).is_err() {
                return Vec::new();
            }
            let text = String::from_utf8_lossy(&bytes);
            // A read that starts inside the file starts inside a line.
            let whole = if from == 0 { &text[..] } else { text.split_once('\n').map_or("", |(_, rest)| rest) };
            let lines: Vec<&str> = whole.split('\n').rev().filter(|line| !line.is_empty()).take(most).collect();
            if from == 0 || lines.len() == most {
                return lines.into_iter().rev().filter_map(|line| serde_json::from_str(line).ok()).collect();
            }
            span = span.saturating_mul(4);
        }
    }

    /// Every slot name of `root` starting with `prefix`, state and record files alike.
    pub fn slot_names(&self, root: &str, prefix: &str) -> Vec<String> {
        let key = repo_key(root);
        let head = format!("{key}.{prefix}");
        let mut slots: Vec<String> = Vec::new();
        for name in self.names().iter().filter(|n| n.starts_with(&head)) {
            let rest = &name[key.len() + 1..];
            let slot = rest.strip_suffix(".jsonl").or_else(|| rest.strip_suffix(".json")).unwrap_or(rest);
            if !slots.iter().any(|s| s == slot) {
                slots.push(slot.to_string());
            }
        }
        slots
    }

    /// `(slot, state)` of every state slot of `root` whose name starts with `prefix`.
    pub fn read_slots(&self, root: &str, prefix: &str) -> Vec<(String, Value)> {
        let key = repo_key(root);
        let head = format!("{key}.{prefix}");
        self.names()
            .iter()
            .filter(|n| n.starts_with(&head) && n.ends_with(".json"))
            .filter_map(|name| {
                let slot = name.get(key.len() + 1..name.len() - ".json".len()).unwrap_or("");
                self.read(root, slot).filter(truthy).map(|state| (slot.to_string(), state))
            })
            .collect()
    }

    /// The state of `slot` (empty for the default slot), or None.
    pub fn read(&self, root: &str, slot: &str) -> Option<Value> {
        read_json(&self.state_path(false, root, slot)?)
    }

    pub fn clear(&self, root: &str, slot: &str) {
        if self.dry_run {
            return;
        }
        if let Some(path) = self.state_path(false, root, slot) {
            let _ = fs::remove_file(path);
        }
    }

    pub fn write(&self, root: &str, state: &Value, slot: &str) {
        if self.dry_run {
            return;
        }
        let Some(path) = self.state_path(true, root, slot) else {
            return;
        };
        let body = format!("{}\n", jstext::to_json(state));
        let _ = open_private(OpenOptions::new().write(true).create(true).truncate(true)).open(path).and_then(|mut f| f.write_all(body.as_bytes()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_records_are_the_newest_lines_in_order() {
        let dir = std::env::temp_dir().join(format!("turn-state-{}", std::process::id()));
        let turns = TurnStore { dir: dir.to_string_lossy().into_owned(), uid: None, dry_run: false };
        for at in 0..5 {
            turns.append_record("repo", "slot", &Value::from(at));
        }
        assert_eq!(turns.read_last_records("repo", "slot", 2), [Value::from(3), Value::from(4)]);
        assert_eq!(turns.read_last_records("repo", "slot", 9).len(), 5);
        // Lines wider than the first span read: the span grows until it holds as many whole lines as are asked for.
        let wide = "x".repeat(super::TAIL_BYTES as usize / 2);
        for n in 0..3 {
            turns.append_record("repo", "wide", &Value::from(format!("{n}{wide}")));
        }
        assert_eq!(turns.read_last_records("repo", "wide", 3), [0, 1, 2].map(|n| Value::from(format!("{n}{wide}"))));
        assert!(turns.read_last_records("repo", "none", 2).is_empty());
        std::fs::remove_dir_all(dir).expect("made");
    }
}
