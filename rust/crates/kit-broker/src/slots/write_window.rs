//! A short window in which one writer's refused or released edit goes ahead of the next build start
//! (scripts/broker/write-window.mjs). The wait a build start does on it belongs to the build runner. Windows live as `<hash>.json` under the build-slot directory's `windows/`.

use std::io;

use kit_base::jspath::{self, Style};
use kit_base::{jstext, Env};
use kit_shell::shell_segments::to_path;
use kit_store::hook_limits::LONG_LIMIT_MS;
use kit_store::tool_writes::hash_of;
use serde_json::{Map, Value};

use super::build_slot_dir::slot_dir;
use super::build_slot_store::{look_at, names_in, read_rec, still_being_written, Look};
use super::edit_place;
use super::iso_time::iso_string;
use super::tree_hold::{covered, Tree, RECURSIVE, TREE};
use crate::js_value;

pub const REFUSED_WINDOW_S: u64 = 10;
pub const FREE_WINDOW_S: u64 = 90;
pub const EDIT_GAP_S: u64 = 30;
/// One edit's hooks run up to the PreToolUse limit, then the PostToolUse limit, before it lands.
pub const IN_FLIGHT_S: u64 = (2.0 * LONG_LIMIT_MS) as u64 / 1000;
pub const BATCH_IDLE_S: u64 = 120;
pub const BATCH_CEILING_S: u64 = 600;
pub const START_WAIT_S: u64 = BATCH_CEILING_S + EDIT_GAP_S;
const MS_PER_SECOND: f64 = 1000.0;
const HASH_CHARS: usize = 16;

pub mod kind {
    pub const REFUSED: &str = "refused";
    pub const FREE: &str = "free";
    pub const SETTLE: &str = "settle";
}

/// Who asks: the working directory relative paths resolve against, and the environment.
#[derive(Clone, Copy)]
pub struct Place<'a> {
    pub cwd: &'a str,
    pub env: &'a Env,
}

const FOLDER: &str = "windows";

fn dir_of(folder: &str, at: Place) -> String {
    jspath::join(Style::native(), &[&slot_dir(at.env), folder])
}

pub(super) fn normalized(file: &str, at: Place) -> String {
    jspath::resolve(Style::native(), at.cwd, &[&to_path(file, at.env)]).replace('\\', "/")
}

fn file_key(file: &str, at: Place) -> String {
    normalized(file, at).to_lowercase()
}

/// The record of `writer`'s edit of `file` in one folder of the slot folder.
pub(super) fn record_path(folder: &str, file: &str, writer: &str, at: Place) -> String {
    let hash = hash_of(format!("{}|{writer}", file_key(file, at)).as_bytes());
    jspath::join(Style::native(), &[&dir_of(folder, at), &format!("{}.json", &hash[..HASH_CHARS])])
}

fn path_of(file: &str, writer: &str, at: Place) -> String {
    record_path(FOLDER, file, writer, at)
}

fn text<'a>(window: &'a Value, key: &str) -> &'a str {
    window.get(key).and_then(Value::as_str).unwrap_or("")
}

fn number(window: &Value, key: &str) -> f64 {
    js_value::number(window.get(key))
}

fn live_windows(now_ms: i64, at: Place) -> io::Result<Vec<Value>> {
    live_in(FOLDER, now_ms, at)
}

/// The records of `folder` whose `until` is after `now_ms`; the rest are deleted, except one still being written.
pub(super) fn live_in(folder: &str, now_ms: i64, at: Place) -> io::Result<Vec<Value>> {
    let dir = dir_of(folder, at);
    std::fs::create_dir_all(&dir)?;
    let mut live = Vec::new();
    for name in names_in(&dir)? {
        let path = jspath::join(Style::native(), &[&dir, &name]);
        match look_at(&path) {
            Look::Record(rec) if number(&rec, "until") > now_ms as f64 => live.push(rec),
            Look::Broken if still_being_written(&path, now_ms) => {}
            Look::Locked | Look::Gone => {}
            _ => {
                let _ = std::fs::remove_file(&path);
            }
        }
    }
    Ok(live)
}

fn mine(writer: &str, now_ms: i64, at: Place) -> io::Result<Vec<Map<String, Value>>> {
    let live = live_windows(now_ms, at)?;
    Ok(live
        .into_iter()
        .filter(|w| w.get("writer").and_then(Value::as_str) == Some(writer))
        .filter_map(|w| match w {
            Value::Object(map) if map.get("file").is_some_and(Value::is_string) => Some(map),
            _ => None,
        })
        .collect())
}

fn save(rec: &Map<String, Value>, writer: &str, at: Place) -> io::Result<()> {
    let file = rec.get("file").and_then(Value::as_str).unwrap_or("");
    std::fs::write(path_of(file, writer, at), jstext::to_json(&Value::Object(rec.clone())))
}

/// When the window's edit began, `None` once it landed.
fn begun(w: &Map<String, Value>) -> Option<f64> {
    finite(w.get("begun"))
}

/// A window on `file` for `writer`, `seconds` long; the record as written. A live one whose edit has not landed keeps its
/// `begun`, and with none the place the refused edit kept gives it (`edit_place`), so a build that asked after the edit's
/// first ask still waits for it.
pub fn open_window(file: &str, writer: &str, seconds: u64, kind: &str, now_ms: i64, at: Place) -> io::Result<Map<String, Value>> {
    std::fs::create_dir_all(dir_of(FOLDER, at))?;
    let path = path_of(file, writer, at);
    let before = read_rec(&path).filter(|w| number(w, "until") > now_ms as f64);
    let kept = || edit_place::first_ask(file, writer, now_ms, at);
    let since = before.as_ref().and_then(Value::as_object).and_then(begun).or_else(kept).unwrap_or(now_ms as f64);
    let mut rec = Map::new();
    rec.insert("file".to_string(), Value::from(normalized(file, at)));
    rec.insert("writer".to_string(), Value::from(writer));
    rec.insert("kind".to_string(), Value::from(kind));
    rec.insert("ts".to_string(), Value::from(iso_string(now_ms)));
    rec.insert("begun".to_string(), Value::from(since));
    rec.insert("until".to_string(), Value::from(now_ms + (seconds * 1000) as i64));
    std::fs::write(path, jstext::to_json(&Value::Object(rec.clone())))?;
    Ok(rec)
}

/// The window of a shell call that waits to rewrite `tree`: a build that asks from now on waits for it.
pub fn open_tree_window(tree: &Tree, writer: &str, seconds: u64, now_ms: i64, at: Place) -> io::Result<()> {
    let mut rec = open_window(&tree.root, writer, seconds, kind::REFUSED, now_ms, at)?;
    rec.insert(TREE.to_string(), Value::from(true));
    rec.insert(RECURSIVE.to_string(), Value::from(tree.recursive));
    save(&rec, writer, at)
}

/// `w.batchStart ?? now`, as the number arithmetic reads it.
fn batch_start(w: &Map<String, Value>, now: f64) -> f64 {
    match w.get("batchStart") {
        None | Some(Value::Null) => now,
        other => js_value::number(other),
    }
}

fn or_zero(value: Option<&Value>) -> f64 {
    match value {
        None | Some(Value::Null) => 0.0,
        other => js_value::number(other),
    }
}

fn finite(value: Option<&Value>) -> Option<f64> {
    value.filter(|v| v.is_number()).and_then(Value::as_f64).filter(|n| n.is_finite())
}

/// `Math.max` and `Math.min`, which answer NaN for a NaN operand.
fn js_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() { f64::NAN } else { a.max(b) }
}

fn js_min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() { f64::NAN } else { a.min(b) }
}

/// The writer's windows with the place of the one on `file`; an edited file with none joins the batch of the others.
/// `None` when the writer has no window.
fn with_own(file: &str, writer: &str, now_ms: i64, at: Place) -> io::Result<Option<(Vec<Map<String, Value>>, usize)>> {
    let mut windows = mine(writer, now_ms, at)?;
    if windows.is_empty() {
        return Ok(None);
    }
    let key = file_key(file, at);
    let own = windows.iter().position(|w| w.get("file").and_then(Value::as_str).is_some_and(|f| file_key(f, at) == key));
    if let Some(own) = own {
        return Ok(Some((windows, own)));
    }
    let mut rec = open_window(file, writer, EDIT_GAP_S, kind::SETTLE, now_ms, at)?;
    if let Some(start) = windows.iter().filter_map(|w| finite(w.get("batchStart"))).reduce(f64::min) {
        let idle = windows.iter().map(|w| or_zero(w.get("idleMs"))).fold(f64::NEG_INFINITY, js_max);
        rec.insert("batchStart".to_string(), Value::from(start));
        rec.insert("idleMs".to_string(), Value::from(idle));
    }
    if let Some(since) = windows.iter().filter_map(|w| finite(w.get("idleSince"))).reduce(f64::max) {
        rec.insert("idleSince".to_string(), Value::from(since));
    }
    windows.push(rec);
    let own = windows.len() - 1;
    Ok(Some((windows, own)))
}

/// The writer's edit of `file` passed the guard: its window ends no sooner than `seconds` from now, until the batch has
/// spent its idle budget, never past its ceiling. The window of another edit under way is not lengthened: a build that asked
/// before this edit began may be waiting on it.
pub fn hold_windows_in_flight(file: &str, writer: &str, seconds: u64, now_ms: i64, at: Place) -> io::Result<()> {
    let now = now_ms as f64;
    let Some((windows, own)) = with_own(file, writer, now_ms, at)? else { return Ok(()) };
    for (place, mut w) in windows.into_iter().enumerate() {
        let waiting = place != own && begun(&w).is_some();
        if place == own && begun(&w).is_none() {
            w.insert("begun".to_string(), Value::from(now));
        }
        let start = batch_start(&w, now);
        let since = finite(w.get("idleSince")).map_or(0.0, |since| (now - since).max(0.0));
        let idle = or_zero(w.get("idleMs")) + since;
        let mut until = js_value::number(w.get("until"));
        if !(waiting || idle >= BATCH_IDLE_S as f64 * MS_PER_SECOND) {
            let ceiling = start + BATCH_CEILING_S as f64 * MS_PER_SECOND;
            until = js_max(until, js_min(now + seconds as f64 * MS_PER_SECOND, ceiling));
        }
        w.insert("batchStart".to_string(), Value::from(start));
        w.insert("idleMs".to_string(), Value::from(idle));
        w.insert("idleSince".to_string(), Value::Null);
        w.insert("until".to_string(), Value::from(until));
        save(&w, writer, at)?;
    }
    Ok(())
}

/// The writer gave the edit of `file` up: its window is over and its place is gone.
pub fn withdraw_window(file: &str, writer: &str, now_ms: i64, at: Place) -> io::Result<()> {
    edit_place::forget(file, writer, at);
    open_window(file, writer, 0, kind::REFUSED, now_ms, at).map(drop)
}

/// The writer's edit of `file` landed: its window, and every one with no edit under way, ends `seconds` later; the window
/// of another edit under way ends no later than it did. The place it kept is gone.
pub fn settle_windows(file: &str, writer: &str, seconds: u64, now_ms: i64, at: Place) -> io::Result<()> {
    edit_place::forget(file, writer, at);
    let now = now_ms as f64;
    let Some((windows, own)) = with_own(file, writer, now_ms, at)? else { return Ok(()) };
    for (place, mut w) in windows.into_iter().enumerate() {
        let ceiling = batch_start(&w, now) + BATCH_CEILING_S as f64 * MS_PER_SECOND;
        let mut until = js_min(now + seconds as f64 * MS_PER_SECOND, ceiling);
        if place != own && begun(&w).is_some() {
            until = js_min(js_value::number(w.get("until")), until);
        } else {
            w.insert("begun".to_string(), Value::Null);
        }
        w.insert("idleSince".to_string(), Value::from(now));
        w.insert("until".to_string(), Value::from(until));
        save(&w, writer, at)?;
    }
    Ok(())
}

/// The windows of other writers in `scope` whose edit began by `asked_ms` and has not landed: what a build that asked then
/// waits for.
pub fn blocking_windows(scope: &[&str], writer: &str, asked_ms: i64, now_ms: i64, at: Place) -> io::Result<Vec<Value>> {
    let under_way = |w: &Value| finite(w.get("begun")).is_some_and(|begun| begun <= asked_ms as f64);
    Ok(live_windows(now_ms, at)?.into_iter().filter(|w| text(w, "writer") != writer && under_way(w) && covered(w, scope, at.env)).collect())
}

/// The edits in `scope` that wait for a build now, whoever makes them.
pub fn waiting_edits(scope: &[&str], now_ms: i64, at: Place) -> io::Result<Vec<Value>> {
    // A landed edit's window keeps its kind until it lapses, but has no beginning.
    let waits = |w: &Value| text(w, "kind") == kind::REFUSED && finite(w.get("begun")).is_some();
    Ok(live_windows(now_ms, at)?.into_iter().filter(|w| waits(w) && covered(w, scope, at.env)).collect())
}

/// When `writer`'s edit of `file`, under way at `asked_ms`, landed. `None` for one that did not: its window is gone or
/// ran out. A later edit of the file may be under way again by now; the time is then `now_ms`.
pub fn landed_at(file: &str, writer: &str, asked_ms: i64, now_ms: i64, at: Place) -> Option<i64> {
    let window = read_rec(&path_of(file, writer, at)).filter(|w| number(w, "until") > now_ms as f64)?;
    match finite(window.get("begun")) {
        None => Some(finite(window.get("idleSince")).map_or(now_ms, |landed| landed as i64)),
        Some(begun) => (begun > asked_ms as f64).then_some(now_ms),
    }
}

/// The newest live window on `file`.
pub fn window_for(file: &str, now_ms: i64, at: Place) -> io::Result<Option<Value>> {
    let key = file_key(file, at);
    let mut found: Vec<Value> = live_windows(now_ms, at)?.into_iter().filter(|w| file_key(text(w, "file"), at) == key).collect();
    found.sort_by(|a, b| jstext::cmp_utf16(text(b, "ts"), text(a, "ts")));
    Ok(found.into_iter().next())
}
