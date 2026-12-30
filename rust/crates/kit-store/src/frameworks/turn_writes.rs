//! The turn's writes ledger and the session ledger (hooks/turn-writes.mjs): which repo-relative paths the Write and
//! Edit calls touched. Machine-local state; every path fails open.

use std::collections::HashMap;
use std::path::Path;

use kit_base::git_index::tracked_paths;
use kit_base::jspath::{self, Style};
use kit_base::paths::{git_root, superproject_of};
use kit_base::repo_fs::{head_commit, index_file};
use kit_base::{local_files, Env};
use serde_json::{json, Value};

use super::hand_writes::{clear_hand_write, safe_name};
use crate::tool_writes::moved_write;
use crate::turn_state::TurnStore;

pub const TURN_WRITES_SLOT: &str = "writes";
const TURN_WRITES_MAX: usize = 300;
const SESSION_RECORDS_MAX: usize = 20_000;
const SESSION_SLOT_PREFIX: &str = "swrites-";

/// The commit HEAD points at, "" with none; read from the repo's files once per event.
pub(crate) fn head_of(root: &str, env: &Env) -> String {
    env.once("head_commit", root, |_| head_commit(root))
}

/// Bytes from the blob id of an index entry to its path: the 20-byte id and 2 bytes of flags.
const ID_BEFORE_PATH: usize = 22;
const ID_BYTES: usize = 20;

/// The blob ids the index of `root` records for those of `rels` it lists, as hex; `None` when only git can read that
/// index. An entry with extended flags yields an id no file has.
pub fn index_blobs<'a>(root: &str, rels: impl IntoIterator<Item = &'a str>) -> Option<HashMap<&'a str, String>> {
    let index = index_file(root)?;
    let Ok(bytes) = std::fs::read(&index) else { return (!Path::new(&index).exists()).then(HashMap::new) };
    let wanted: HashMap<&[u8], &str> = rels.into_iter().map(|rel| (rel.as_bytes(), rel)).collect();
    let listed = tracked_paths(&bytes)?.into_iter().filter_map(|path| Some((path, *wanted.get(path)?)));
    let id = |path: &[u8]| {
        let at = path.as_ptr() as usize - bytes.as_ptr() as usize - ID_BEFORE_PATH;
        bytes[at..at + ID_BYTES].iter().map(|byte| format!("{byte:02x}")).collect()
    };
    Some(listed.map(|(path, rel)| (rel, id(path))).collect())
}

/// The blob id of one path; `Some(None)` when the index does not list it.
pub(crate) fn index_blob(root: &str, rel: &str) -> Option<Option<String>> {
    index_blobs(root, [rel]).map(|mut blobs| blobs.remove(rel))
}

/// Repo-relative with `/`, the shape `git diff --cached --name-only` prints; empty when the file is in no repo. The repo
/// is that of the file's nearest existing folder, so two spellings of one folder give one answer.
pub fn repo_relative(file: &str, env: &Env) -> String {
    if file.is_empty() {
        return String::new();
    }
    let style = Style::native();
    let mut dir = jspath::dirname(style, file);
    let mut unborn = vec![jspath::basename(style, file).to_string()];
    while !local_files::exists(&dir) {
        let up = jspath::dirname(style, &dir);
        if up == dir {
            break;
        }
        unborn.insert(0, jspath::basename(style, &dir).to_string());
        dir = up;
    }
    let top = git_root(&dir, env);
    if top.is_empty() {
        return String::new();
    }
    let real = |path: &str| jspath::realpath(path).map(|real| jspath::slashed(&real).trim_end_matches('/').to_string());
    // Many files of one event lie in one folder.
    let below = env.once("folder_in_repo", &format!("{top}\0{dir}"), |_| Some(real(&dir)?.strip_prefix(&real(&top)?)?.trim_start_matches('/').to_string()));
    let Some(below) = below else { return String::new() };
    let separator = if below.is_empty() { "" } else { "/" };
    format!("{below}{separator}{}", unborn.join("/"))
}

/// The superproject of the repo at `root`, "" when none: the repo above it whose index lists it.
pub fn superproject(root: &str, env: &Env) -> String {
    let above = git_root(&jspath::dirname(Style::native(), root), env);
    if above.is_empty() {
        return above;
    }
    let rel = repo_relative(root, env);
    match index_blob(&above, &rel) {
        Some(Some(_)) => above,
        Some(None) => String::new(),
        None => superproject_of(root, env),
    }
}

fn session_slot(session: &str) -> String {
    format!("{SESSION_SLOT_PREFIX}{}", safe_name(session))
}

fn number_of(value: Option<&Value>) -> f64 {
    value.and_then(Value::as_f64).unwrap_or(0.0)
}

fn text_of<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Value::as_str).filter(|s| !s.is_empty())
}

fn files_of(state: Option<&Value>) -> Vec<Value> {
    state.and_then(|s| s.get("files")).and_then(Value::as_array).cloned().unwrap_or_default()
}

/// Records a tool write in the turn and session ledgers; the repo-relative path, empty when the file is in no repo.
pub fn record_turn_write(turns: &TurnStore, root: &str, file: &str, session: &str, now_ms: i64, env: &Env) -> String {
    let rel = repo_relative(file, env);
    if rel.is_empty() {
        return rel;
    }
    if !session.is_empty() {
        record_session_write(turns, root, &rel, session, env);
        clear_hand_write(turns, root, session, &rel);
    }
    let mut files = files_of(turns.read(root, TURN_WRITES_SLOT).as_ref());
    files.push(json!({ "p": rel, "ts": now_ms }));
    let kept = files.split_off(files.len().saturating_sub(TURN_WRITES_MAX));
    turns.write(root, &json!({ "files": kept }), TURN_WRITES_SLOT);
    rel
}

fn push_new(list: &mut Vec<String>, item: &str) {
    if !list.iter().any(|p| p == item) {
        list.push(item.to_string());
    }
}

/// Paths written at or after `since_ms` (0 = every recorded path), each once, in the order first written.
pub fn turn_writes(turns: &TurnStore, root: &str, since_ms: f64) -> Vec<String> {
    let mut out = Vec::new();
    for file in files_of(turns.read(root, TURN_WRITES_SLOT).as_ref()) {
        if let Some(path) = text_of(&file, "p").filter(|_| number_of(file.get("ts")) >= since_ms) {
            push_new(&mut out, path);
        }
    }
    out
}

/// When the current turn started, by the request-capture snapshot; 0 when unavailable.
pub fn turn_start_ms(turns: &TurnStore, root: &str) -> f64 {
    let snapshot = turns.read(root, "request-capture");
    match snapshot.as_ref().and_then(|s| s.get("ts")) {
        Some(Value::String(text)) => Some(crate::js::number(text)).filter(|n| !n.is_nan()).unwrap_or(0.0),
        value => number_of(value),
    }
}

/// One appended record per write, so the writers of a session never drop each other's paths.
fn record_session_write(turns: &TurnStore, root: &str, rel: &str, session: &str, env: &Env) {
    let head = head_of(root, env);
    let record = if head.is_empty() { json!({ "p": rel }) } else { json!({ "p": rel, "h": head }) };
    turns.append_record(root, &session_slot(session), &record);
}

/// The mark of a record whose file another writer's call may have changed.
const DOUBTED: &str = "d";

/// The paths of a session slot and the HEAD each was last written at.
fn session_ledger(turns: &TurnStore, root: &str, slot: &str) -> (Vec<String>, HashMap<String, String>) {
    let legacy = turns.read(root, slot);
    let mut files = Vec::new();
    for path in files_of(legacy.as_ref()).iter().filter_map(Value::as_str) {
        push_new(&mut files, path);
    }
    let mut heads: HashMap<String, String> = legacy
        .as_ref()
        .and_then(|s| s.get("heads"))
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .filter_map(|(path, head)| Some((path.clone(), head.as_str()?.to_string())))
        .collect();
    let records = turns.read_records(root, slot);
    for record in records.iter().skip(records.len().saturating_sub(SESSION_RECORDS_MAX)) {
        let Some(path) = text_of(record, "p") else { continue };
        push_new(&mut files, path);
        if let Some(head) = text_of(record, "h") {
            heads.insert(path.to_string(), head.to_string());
        }
    }
    (files, heads)
}

/// Activity inside a submodule counts as this session authoring its gitlink in the superproject.
pub fn record_submodule_activity(turns: &TurnStore, sub_root: &str, session: &str, env: &Env) {
    if session.is_empty() || sub_root.is_empty() {
        return;
    }
    let super_root = superproject(sub_root, env);
    if super_root.is_empty() {
        return;
    }
    // The submodule's own folder is named by the repo of the folder above it, which is the superproject.
    let rel = repo_relative(sub_root, env);
    if !rel.is_empty() {
        record_session_write(turns, &super_root, &rel, session, env);
    }
}

/// The HEAD commit at this session's latest write of each path.
pub fn session_write_heads(turns: &TurnStore, root: &str, session: &str) -> HashMap<String, String> {
    if session.is_empty() {
        return HashMap::new();
    }
    session_ledger(turns, root, &session_slot(session)).1
}

pub fn session_writes(turns: &TurnStore, root: &str, session: &str) -> Vec<String> {
    if session.is_empty() {
        return Vec::new();
    }
    session_ledger(turns, root, &session_slot(session)).0
}

// Workflow-store paths are written by cap/t through the shell, so no Write hook sees them.
fn is_store(path: &str) -> bool {
    path.starts_with(".ai/") || path.contains("/.ai/")
}

/// Paths of `paths` this session never wrote; empty when the session has no ledger.
pub fn foreign_paths(turns: &TurnStore, root: &str, paths: &[String], session: &str, env: &Env) -> Vec<String> {
    let mine = session_writes(turns, root, session);
    if mine.is_empty() {
        return Vec::new();
    }
    paths
        .iter()
        .filter(|p| !is_store(p) && !mine.contains(p) && !moved_write(turns, root, p, session, env) && !lock_of_own_crate(p, &mine))
        .cloned()
        .collect()
}

const LOCK_FILE: &str = "Cargo.lock";
const MANIFEST_FILE: &str = "Cargo.toml";

/// A lock cargo regenerated for a crate this session wrote (a manifest beside it or beneath its folder).
fn lock_of_own_crate(path: &str, mine: &[String]) -> bool {
    let Some(dir) = path.strip_suffix(LOCK_FILE).filter(|d| d.is_empty() || d.ends_with('/')) else { return false };
    mine.iter().any(|p| p.starts_with(dir) && (p.strip_prefix(dir) == Some(MANIFEST_FILE) || p.ends_with(&format!("/{MANIFEST_FILE}"))))
}

/// Records a path a tool other than Write changed as this session's own.
pub fn record_session_path(turns: &TurnStore, root: &str, rel: &str, session: &str, env: &Env) {
    if !session.is_empty() && !rel.is_empty() {
        record_session_write(turns, root, rel, session, env);
    }
}

/// [`record_session_path`] for a path that another writer's call, running at the same time, may have changed instead.
pub fn record_doubted_path(turns: &TurnStore, root: &str, rel: &str, session: &str, env: &Env) {
    if !session.is_empty() && !rel.is_empty() {
        turns.append_record(root, &session_slot(session), &json!({ "p": rel, "h": head_of(root, env), DOUBTED: true }));
    }
}

/// The HEAD at this session's latest undoubted write of each path, "" where none was recorded. A path that is in the
/// session's writes and not here is credited to it only because its call ran beside another writer's.
pub fn session_sure_heads(turns: &TurnStore, root: &str, session: &str) -> HashMap<String, String> {
    let slot = session_slot(session);
    let mut sure: HashMap<String, String> = files_of(turns.read(root, &slot).as_ref()).iter().filter_map(|path| Some((path.as_str()?.to_string(), String::new()))).collect();
    for record in turns.read_records(root, &slot).iter().filter(|record| record.get(DOUBTED).is_none()) {
        if let Some(path) = text_of(record, "p") {
            sure.insert(path.to_string(), text_of(record, "h").unwrap_or("").to_string());
        }
    }
    sure
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionCount {
    pub session: String,
    pub count: usize,
}

/// Sessions whose ledger holds any of `paths`, most paths first.
pub fn sessions_writing(turns: &TurnStore, root: &str, paths: &[String]) -> Vec<SessionCount> {
    let mut found: Vec<SessionCount> = turns
        .slot_names(root, SESSION_SLOT_PREFIX)
        .iter()
        .filter_map(|slot| {
            let count = session_ledger(turns, root, slot).0.iter().filter(|f| paths.contains(f)).count();
            let session = slot.strip_prefix(SESSION_SLOT_PREFIX).unwrap_or(slot).to_string();
            (count > 0).then_some(SessionCount { session, count })
        })
        .collect();
    found.sort_by(|a, b| b.count.cmp(&a.count));
    found
}
