//! What the Codex sessions of this machine logged lately, read from their rollouts (hooks/lib/codex-rollouts.mjs): one JSON
//! row a line under `<CODEX_HOME>/sessions/<year>/<month>/<day>/`, the first naming the session's working directory. A
//! rollout's file times do not follow its appends, so the last row's own timestamp says whether a session is live. Every
//! unreadable file or row is skipped: a record not read excuses nothing.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::rc::Rc;
use std::sync::LazyLock;

use kit_base::jspath::{self, Style};
use kit_base::Env;
use kit_store::tickets::js_text::date_parse;
use regex::Regex;
use serde_json::Value;

const DAY_FOLDERS_READ: usize = 7;
const HEAD_BYTES: u64 = 1 << 16;
const PROBE_BYTES: u64 = 1 << 16;
const TAIL_BYTES: u64 = 1 << 23;
const PATCH_MARK: &str = "\"FileChange\"";
const CALL_MARK: &str = "_call";

static ROW_STAMP: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?m)^\{"timestamp":"([^"]+)""#).expect("a fixed pattern"));
static CWD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#""cwd":("(?:[^"\\]|\\[^\n\r])*")"#).expect("a fixed pattern"));

/// One file of a completed patch.
#[derive(Clone, Debug)]
pub struct Change {
    pub path: String,
    pub kind: String,
    pub content: Option<Value>,
    pub diff: Option<String>,
    pub moved: bool,
    /// None when the row's time cannot be read.
    pub at: Option<i64>,
}

#[derive(Debug)]
pub struct Session {
    pub cwd: String,
    /// Oldest first.
    pub changes: Vec<Change>,
    /// A tool call has no result yet.
    pub open: bool,
}

struct Held {
    size: u64,
    /// None when the last row shows no readable time, which counts as now.
    last_at: Option<i64>,
    session: Option<Rc<Session>>,
}

/// The rollouts as one call sees them: a file is read again only when its size changed.
pub struct Rollouts {
    home: String,
    held: RefCell<HashMap<String, Held>>,
}

/// A folder's names, latest first; none when it cannot be listed.
fn names(dir: &str) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut names: Vec<String> = entries.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    names.sort_by(|a, b| b.encode_utf16().cmp(a.encode_utf16()));
    names
}

fn join(dir: &str, name: &str) -> String {
    jspath::join(Style::native(), &[dir, name])
}

fn slice(file: &mut File, from: u64, length: u64) -> std::io::Result<String> {
    file.seek(SeekFrom::Start(from))?;
    let mut bytes = Vec::new();
    file.take(length).read_to_end(&mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn tail(file: &mut File, size: u64, bytes: u64) -> std::io::Result<String> {
    slice(file, size.saturating_sub(bytes), size.min(bytes))
}

fn text_of<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or("")
}

fn truthy(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64() != Some(0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

fn patches_of(row: &Value) -> Vec<Change> {
    let Some(item) = row.get("payload").and_then(|payload| payload.get("item")) else { return Vec::new() };
    if text_of(item, "type") != "FileChange" || text_of(item, "status") != "completed" {
        return Vec::new();
    }
    let at = date_parse(text_of(row, "timestamp"));
    let Some(changes) = item.get("changes").and_then(Value::as_object) else { return Vec::new() };
    changes
        .iter()
        .map(|(path, change)| Change {
            path: path.clone(),
            kind: text_of(change, "type").to_string(),
            content: change.get("content").filter(|v| !v.is_null()).cloned(),
            diff: change.get("unified_diff").and_then(Value::as_str).map(str::to_string),
            moved: truthy(change.get("move_path")),
            at,
        })
        .collect()
}

fn read_session(file: &mut File, size: u64) -> Option<Session> {
    let head = slice(file, 0, size.min(HEAD_BYTES)).ok()?;
    let cwd = match CWD.captures(&head) {
        Some(found) => serde_json::from_str::<String>(&found[1]).ok()?,
        None => String::new(),
    };
    let mut changes = Vec::new();
    let mut calls: HashSet<String> = HashSet::new();
    for line in tail(file, size, TAIL_BYTES).ok()?.split('\n') {
        if !line.contains(PATCH_MARK) && !line.contains(CALL_MARK) {
            continue;
        }
        let Ok(row) = serde_json::from_str::<Value>(line) else { continue };
        let Some(payload) = row.get("payload").filter(|p| truthy(Some(p))) else { continue };
        let id = payload.get("call_id").map(Value::to_string).unwrap_or_default();
        match text_of(payload, "type") {
            "custom_tool_call" | "function_call" => {
                calls.insert(id);
            }
            "custom_tool_call_output" | "function_call_output" => {
                calls.remove(&id);
            }
            _ => changes.extend(patches_of(&row)),
        }
    }
    Some(Session { cwd, changes, open: !calls.is_empty() })
}

fn last_row_at(file: &mut File, size: u64) -> std::io::Result<Option<i64>> {
    let probe = tail(file, size, PROBE_BYTES)?;
    Ok(ROW_STAMP.captures_iter(&probe).last().and_then(|row| date_parse(&row[1])))
}

impl Rollouts {
    pub fn new(env: &Env) -> Rollouts {
        let home = env.non_empty("CODEX_HOME").map_or_else(|| join(&env.home_dir(), ".codex"), str::to_string);
        Rollouts { home, held: RefCell::new(HashMap::new()) }
    }

    fn files(&self) -> Vec<String> {
        let root = join(&self.home, "sessions");
        let mut days = Vec::new();
        for year in names(&root) {
            let year = join(&root, &year);
            for month in names(&year) {
                let month = join(&year, &month);
                days.extend(names(&month).iter().map(|day| join(&month, day)));
            }
        }
        days.iter()
            .take(DAY_FOLDERS_READ)
            .flat_map(|dir| names(dir).into_iter().filter(|f| f.ends_with(".jsonl")).map(move |f| join(dir, &f)))
            .collect()
    }

    fn session(&self, path: &str, since_ms: i64) -> Option<Rc<Session>> {
        let size = std::fs::metadata(path).ok()?.len();
        let mut held = self.held.borrow_mut();
        if held.get(path).is_none_or(|h| h.size != size) {
            let last_at = last_row_at(&mut File::open(path).ok()?, size).ok()?;
            held.insert(path.to_string(), Held { size, last_at, session: None });
        }
        let entry = held.get_mut(path)?;
        if entry.last_at.is_some_and(|at| at < since_ms) {
            return None;
        }
        if entry.session.is_none() {
            entry.session = Some(Rc::new(read_session(&mut File::open(path).ok()?, size)?));
        }
        entry.session.clone()
    }

    /// Each session that logged a row at or after `since_ms`; the patches and open calls of the tail of its rollout.
    pub fn sessions(&self, since_ms: i64) -> Vec<Rc<Session>> {
        self.files().iter().filter_map(|path| self.session(path, since_ms)).collect()
    }
}
