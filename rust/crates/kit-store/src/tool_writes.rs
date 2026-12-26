//! The accepted-writes ledger (hooks/lib/tool-writes.mjs): what an Edit or Write tool left in a file, by hash.
//! A writer is `session|agent`; `root` is the checkout and `rel` a repo-relative path. Every read fails open.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use kit_base::exec::{git_try, GIT_LIMIT_MS};
use kit_base::jspath::{self, Style};
use kit_base::runner::{run_program, Program};
use kit_base::stat_cache::mtime_ms;
use kit_base::Env;
use serde_json::{Map, Value};

use crate::frameworks::turn_writes::{head_of, index_blob};
use crate::tickets::tool_text::{to_crlf, to_lf};
use crate::tickets::tool_write_ledger::{append_tool_write_entries, tool_write_entries};
use crate::turn_state::TurnStore;

pub use crate::tickets::tool_text::{hash_of, predicted_hashes};

const HASH_MAX_BYTES: u64 = 1 << 20;
const CONFIRMED_SLACK_MS: f64 = 5000.0;
/// How far a file's time may lead the record of its own save.
const SAVE_CLOCK_SLACK_MS: f64 = 100.0;

pub fn writer_id(session: &str, agent: &str) -> String {
    if session.is_empty() { String::new() } else { format!("{session}|{agent}") }
}

pub fn writer_session(writer: &str) -> &str {
    writer.split('|').next().unwrap_or("")
}

pub fn writer_agent(writer: &str) -> &str {
    writer.split('|').nth(1).unwrap_or("")
}

pub fn is_main_thread(writer: &str) -> bool {
    !writer_session(writer).is_empty() && writer_agent(writer).is_empty()
}

/// One writer: a subagent by agent id alone, the main thread by session.
pub fn same_writer_id(a: &str, b: &str) -> bool {
    if !writer_agent(a).is_empty() || !writer_agent(b).is_empty() {
        writer_agent(a) == writer_agent(b)
    } else {
        a == b
    }
}

fn entry(rel: &str, hash: &str, now_ms: i64, writer: &str, confirmed: bool, mark: Option<&str>) -> Value {
    let mut row = Map::new();
    row.insert("p".into(), Value::from(rel));
    row.insert("h".into(), Value::from(hash));
    row.insert("ts".into(), Value::from(now_ms));
    row.insert("w".into(), Value::from(writer));
    row.insert("c".into(), Value::from(confirmed));
    if let Some(mark) = mark {
        row.insert(mark.into(), Value::from(true));
    }
    Value::Object(row)
}

fn text<'a>(row: &'a Value, key: &str) -> &'a str {
    row.get(key).and_then(Value::as_str).unwrap_or("")
}

fn time(row: &Value) -> f64 {
    row.get("ts").and_then(Value::as_f64).unwrap_or(0.0)
}

fn flag(row: &Value, key: &str) -> bool {
    row.get(key) == Some(&Value::Bool(true))
}

/// Adds a confirmed entry; `foreign` marks a file that no longer held what its tool was told to write.
pub fn record_tool_write(turns: &TurnStore, root: &str, rel: &str, hash: &str, now_ms: i64, writer: &str, foreign: bool) {
    if !rel.is_empty() && !hash.is_empty() {
        append_tool_write_entries(turns, root, &[entry(rel, hash, now_ms, writer, true, foreign.then_some("f"))]);
    }
}

/// True when the text of `file` still holds what the tool was told to write.
pub fn holds_input(file: &Path, tool_input: &Value) -> bool {
    let Ok(bytes) = std::fs::read(file) else { return false };
    let text = to_lf(&String::from_utf8_lossy(&bytes));
    if let Some(content) = tool_input.get("content").and_then(Value::as_str) {
        return text == to_lf(content);
    }
    match tool_input.get("new_string") {
        None | Some(Value::Null) => true,
        Some(value) => value.as_str().is_some_and(|new| text.contains(&to_lf(new))),
    }
}

/// The id git gives a file of these bytes.
fn blob_id(bytes: &[u8]) -> String {
    let mut object = format!("blob {}\0", bytes.len()).into_bytes();
    object.extend_from_slice(bytes);
    hash_of(&object)
}

/// True when git stores `bytes`, as they are or with LF endings, as the blob `id`.
pub fn is_blob(bytes: &[u8], id: &str) -> bool {
    id == blob_id(bytes) || id == blob_id(to_lf(&String::from_utf8_lossy(bytes)).as_bytes())
}

/// Whether the file holds what is committed, read from files: its bytes are the blob the index lists, in a repo with a
/// commit. A change staged and not committed reads as committed, since HEAD's text is
/// in git's packed objects. Git is asked only about an index this cannot read.
fn committed_and_clean(root: &str, rel: &str, bytes: &[u8], env: &Env) -> bool {
    if head_of(root, env).is_empty() {
        return false;
    }
    match index_blob(root, rel) {
        Some(listed) => listed.is_some_and(|id| is_blob(bytes, &id)),
        None => git_try(&["ls-files", "--error-unmatch", "--", rel], root, env).ok && git_try(&["diff", "--quiet", "HEAD", "--", rel], root, env).ok,
    }
}

/// Records the unconfirmed entries for the content `tool_input` leaves; an unreadable or new file has no prediction.
pub fn record_predicted_write(turns: &TurnStore, root: &str, rel: &str, file: &Path, tool_input: &Value, writer: &str, now_ms: i64, env: &Env) {
    if rel.is_empty() || file.as_os_str().is_empty() {
        return;
    }
    let is_write = tool_input.get("content").is_some_and(Value::is_string);
    let mut bytes = None;
    if !is_write {
        let Ok(meta) = std::fs::metadata(file) else { return };
        if meta.len() <= HASH_MAX_BYTES {
            let Ok(read) = std::fs::read(file) else { return };
            bytes = Some(read);
        }
    }
    let current = bytes.as_deref().map(String::from_utf8_lossy);
    let hashes = predicted_hashes(current.as_deref(), tool_input);
    if hashes.is_empty() {
        return;
    }
    // Did the edit start from committed text, or from what this session's own earlier clean-based write left?
    let clean = is_write || bytes.as_deref().is_some_and(|bytes| committed_and_clean(root, rel, bytes, env)) || {
        let start = bytes.as_deref().map(hash_of).unwrap_or_default();
        let session = writer_session(writer);
        tool_write_entries(turns, root, rel)
            .iter()
            .any(|e| text(e, "h") == start && flag(e, "k") && writer_session(text(e, "w")) == session)
    };
    let entries: Vec<Value> = hashes.iter().map(|h| entry(rel, h, now_ms, writer, false, clean.then_some("k"))).collect();
    append_tool_write_entries(turns, root, &entries);
}

/// Writers whose clean-based predicted write left exactly `current_hash` in `rel`.
pub fn clean_writers(turns: &TurnStore, root: &str, rel: &str, current_hash: &str) -> Vec<String> {
    tool_write_entries(turns, root, rel)
        .iter()
        .filter(|e| text(e, "h") == current_hash && flag(e, "k"))
        .map(|e| text(e, "w").to_string())
        .collect()
}

/// Destination to source for every rename git has staged.
pub fn staged_renames(root: &str, env: &Env) -> HashMap<String, String> {
    let mut renames = HashMap::new();
    let listing = git_try(&["diff", "--cached", "-M", "--name-status", "-z"], root, env);
    if !listing.ok {
        return renames;
    }
    let mut parts = listing.out.split('\0');
    while let Some(status) = parts.next() {
        if status.starts_with(['R', 'C']) {
            let (from, to) = (parts.next(), parts.next());
            if let (true, Some(from), Some(to)) = (status.starts_with('R'), from, to) {
                renames.insert(to.to_string(), from.to_string());
            }
        } else {
            parts.next();
        }
    }
    renames
}

/// The staged bytes of `rel`, `None` when git fails or they exceed the hashable size.
fn staged_blob(root: &str, rel: &str, env: &Env) -> Option<Vec<u8>> {
    let spec = format!(":{rel}");
    let args = ["-C", root, "cat-file", "blob", &spec];
    let ran = run_program(&Program { program: "git", args: &args, cwd: root, env, stdin: None, limit_ms: Some(GIT_LIMIT_MS) });
    (ran.succeeded() && ran.stdout.len() as u64 <= HASH_MAX_BYTES).then_some(ran.stdout)
}

/// True when git stages `rel` as the rename of a path whose confirmed entry of `session` holds the staged content.
pub fn moved_write(turns: &TurnStore, root: &str, rel: &str, session: &str, env: &Env) -> bool {
    if session.is_empty() {
        return false;
    }
    let Some(from) = staged_renames(root, env).remove(rel).filter(|from| !from.is_empty()) else { return false };
    let Some(staged) = staged_blob(root, rel, env).filter(|bytes| !bytes.is_empty()) else { return false };
    let hash = hash_of(&staged);
    tool_write_entries(turns, root, &from)
        .iter()
        .any(|e| flag(e, "c") && text(e, "h") == hash && writer_session(text(e, "w")) == session)
}

/// The recording writer predicted other content for this save, so the record is of something else's write.
fn contradicts_prediction(entries: &[Value], record: &Value) -> bool {
    let Some(recorded) = record.get("ts").and_then(Value::as_f64) else { return false };
    let own: Vec<&Value> = entries.iter().filter(|e| same_writer_id(text(e, "w"), text(record, "w")) && time(e) <= recorded).collect();
    let previous = own.iter().filter(|e| flag(e, "c") && time(e) < recorded).map(|e| time(e)).fold(0.0, f64::max);
    let mut predicted = own.iter().filter(|e| !flag(e, "c") && time(e) > previous).peekable();
    predicted.peek().is_some() && !predicted.any(|e| text(e, "h") == text(record, "h"))
}

/// True when another writer's tool (or, with `own_confirmed`, `by_writer`'s confirmed one) left one of `hashes` in `rel`
/// at or after `since_ms`.
pub fn tool_write_proves(turns: &TurnStore, root: &str, rel: &str, since_ms: i64, hashes: &[String], by_writer: &str, own_confirmed: bool) -> bool {
    let hashes: HashSet<&str> = hashes.iter().map(String::as_str).filter(|h| !h.is_empty()).collect();
    if hashes.is_empty() {
        return false;
    }
    let entries = tool_write_entries(turns, root, rel);
    entries.iter().any(|e| {
        let confirmed = !matches!(e.get("c"), None | Some(Value::Null | Value::Bool(false)));
        hashes.contains(text(e, "h"))
            && !(!by_writer.is_empty() && same_writer_id(text(e, "w"), by_writer) && !(own_confirmed && flag(e, "c")))
            && time(e) >= since_ms as f64 - if confirmed { CONFIRMED_SLACK_MS } else { 0.0 }
            && !(flag(e, "f") && contradicts_prediction(&entries, e))
    })
}

fn confirmed_entries(turns: &TurnStore, root: &str, rel: &str) -> (Vec<Value>, Vec<Value>) {
    let entries = tool_write_entries(turns, root, rel);
    let confirmed = entries.iter().filter(|e| flag(e, "c")).cloned().collect();
    (entries, confirmed)
}

/// True when the file holds the content of its latest confirmed tool write, as is, LF or CRLF.
pub fn holds_last_tool_write(turns: &TurnStore, root: &str, rel: &str) -> bool {
    let (_, confirmed) = confirmed_entries(turns, root, rel);
    if confirmed.is_empty() {
        return false;
    }
    let last_ts = confirmed.iter().map(time).fold(f64::NEG_INFINITY, f64::max);
    let last: HashSet<&str> = confirmed.iter().filter(|e| time(e) == last_ts).map(|e| text(e, "h")).collect();
    content_hash_variants(root, rel).iter().any(|h| last.contains(h.as_str()))
}

/// The latest confirmed tool write of `rel`, when the file holds its content and it is what the writer predicted.
fn judged_write(turns: &TurnStore, root: &str, rel: &str) -> Option<Value> {
    if !holds_last_tool_write(turns, root, rel) {
        return None;
    }
    let (entries, confirmed) = confirmed_entries(turns, root, rel);
    let record = confirmed.iter().reduce(|last, e| if time(e) >= time(last) { e } else { last })?;
    let foreign = !matches!(record.get("f"), None | Some(Value::Null | Value::Bool(false)));
    (!foreign && !contradicts_prediction(&entries, record)).then(|| record.clone())
}

/// True when the file holds what a judged tool write left in it, whenever it was last saved.
pub fn holds_judged_content(turns: &TurnStore, root: &str, rel: &str) -> bool {
    judged_write(turns, root, rel).is_some()
}

/// True when it holds that content and it was not saved since the record.
pub fn last_save_was_tool_write(turns: &TurnStore, root: &str, rel: &str) -> bool {
    judged_write(turns, root, rel).is_some_and(|record| {
        std::fs::metadata(jspath::join(Style::native(), &[root, rel]))
            .is_ok_and(|meta| mtime_ms(&meta) <= time(&record) + SAVE_CLOCK_SLACK_MS)
    })
}

/// The hashes of the file as is, with LF and with CRLF endings; empty when missing or too large.
pub fn content_hash_variants(root: &str, rel: &str) -> Vec<String> {
    let file = jspath::join(Style::native(), &[root, rel]);
    if !std::fs::metadata(&file).is_ok_and(|meta| meta.len() <= HASH_MAX_BYTES) {
        return Vec::new();
    }
    let Ok(bytes) = std::fs::read(file) else { return Vec::new() };
    let text = String::from_utf8_lossy(&bytes);
    let mut hashes: Vec<String> = Vec::new();
    for hash in [hash_of(&bytes), hash_of(to_lf(&text).as_bytes()), hash_of(to_crlf(&text).as_bytes())] {
        if !hashes.contains(&hash) {
            hashes.push(hash);
        }
    }
    hashes
}
