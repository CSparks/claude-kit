//! With `"edits_first": "on"` in the budget file, a queued build lets the edits waiting on its crates go first: once per
//! build, and every time while the crate does not compile. A build of a crate that does not compile also holds until an edit
//! lands in it, at most `BROKEN_HOLD_MS` from the failure. It only delays a start: an edit still waits for every running
//! build (KIT-D240).

use std::io;
use std::path::Path;
use std::time::UNIX_EPOCH;

use hook_file_rules::broken_crates::{Marker, Markers};
use kit_base::jspath::{self, Style};
use kit_base::local_files;
use kit_broker::build_budget::project_switch;
use kit_broker::slots::build_slot_dir::slot_dir;
use kit_broker::slots::cargo_scope_dirs::in_scope;
use kit_broker::slots::build_write_hold::{build_hold_conflict, HoldContext};
use kit_broker::slots::iso_time::date_parse;
use kit_broker::slots::queue_order::text;
use kit_broker::slots::write_window::{waiting_edits, Place};
use kit_store::tool_writes::hash_of;
use serde_json::{json, Value};

use crate::machine::Machine;

/// The ticket field that says this queued build stands aside for an edit: neither the queue nor the edit counts it as ahead.
pub const YIELDS: &str = "yieldsToEdits";
/// How long a build waits for the edits of its turn once no running build compiles their files.
const TURN_MS: i64 = 30_000;
/// How long after a failure a build of the broken crate waits for an edit that never comes.
const BROKEN_HOLD_MS: i64 = 90_000;
/// How long after a failure every waiting edit of the crate, not only one turn's, goes first.
const BREAK_MS: i64 = 240_000;

pub fn is_on(machine: &Machine) -> bool {
    project_switch(&machine.config_file(), "edits_first", machine.cwd).is_some_and(|value| value.eq_ignore_ascii_case("on"))
}

#[derive(Default)]
enum Turn {
    #[default]
    Unused,
    /// The edits it stands aside for, and since when no build has compiled any of their files.
    Taking { edits: Vec<Value>, free_since: Option<i64> },
    Used,
}

#[derive(Default)]
pub struct EditsFirst {
    pub on: bool,
    turn: Turn,
}

fn failed_dir(at: Place) -> String {
    jspath::join(Style::native(), &[&slot_dir(at.env), "failed-builds"])
}

/// Notes, before the build lets go of its sources, that the compile of `scope` which closed them at `took_ms` failed. The
/// broken-crate mark is written only after the failing call returns, by when a fix may have landed.
pub fn note_failed_build(scope: &[String], took_ms: i64, at: Place) {
    let dir = failed_dir(at);
    let record = json!({ "scope": scope, "took": took_ms }).to_string();
    let name = format!("{}.json", hash_of(scope.join("|").as_bytes()));
    // A courtesy to later builds: without it they compare against the mark's own time.
    let _ = std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(jspath::join(Style::native(), &[&dir, &name]), record));
}

/// When the failed compile behind `mark` closed the sources: the latest noted one over its crate, else the mark's time.
fn failed_at(mark: &Marker, checked_ms: i64, at: Place) -> i64 {
    let lib = jspath::join(Style::native(), &[&mark.crate_dir, "src", "lib.rs"]);
    let noted = local_files::entries(&failed_dir(at)).into_iter().flatten().filter_map(|entry| {
        let record: Value = serde_json::from_slice(&local_files::read(&entry.path().to_string_lossy()).ok()?).ok()?;
        let scope: Vec<&str> = record.get("scope")?.as_array()?.iter().filter_map(Value::as_str).collect();
        record.get("took")?.as_i64().filter(|took| *took <= checked_ms && in_scope(&lib, &scope))
    });
    noted.max().unwrap_or(checked_ms)
}

fn modified_ms(path: &Path) -> Option<i64> {
    let at = path.metadata().ok()?.modified().ok()?;
    i64::try_from(at.duration_since(UNIX_EPOCH).ok()?.as_millis()).ok()
}

/// Whether a source or manifest under `dir` was written after `since_ms`, however it was written.
pub(crate) fn written_since(dir: &Path, since_ms: i64, counts: &dyn Fn(&Path) -> bool) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else { return false };
    entries.flatten().any(|entry| {
        let (path, name) = (entry.path(), entry.file_name().to_string_lossy().into_owned());
        if path.is_dir() {
            name != "target" && !name.starts_with('.') && written_since(&path, since_ms, counts)
        } else {
            (name.ends_with(".rs") || name == "Cargo.toml") && modified_ms(&path).is_some_and(|at| at > since_ms) && counts(&path)
        }
    })
}

fn is_fixed(mark: &Marker, failed_ms: i64) -> bool {
    let changed = !mark.hash.is_empty() && local_files::read(&mark.file).map_or(true, |bytes| hash_of(&bytes) != mark.hash);
    changed || written_since(Path::new(&mark.crate_dir), failed_ms, &|_| true)
}

fn is_held(edit: &Value, now_ms: i64, at: Place) -> io::Result<bool> {
    let context = HoldContext { cwd: at.cwd, env: at.env, kit_root: "", now_ms, unreachable: &|_| false };
    // No writer: the build of the edit's own writer holds its file too.
    Ok(build_hold_conflict(text(edit, "file"), "-", None, context)?.is_some())
}

impl EditsFirst {
    /// What the build of `scope` stands aside for at `now_ms`, `None` when it may start.
    pub fn window(&mut self, scope: &[&str], now_ms: i64, at: Place) -> io::Result<Option<Value>> {
        if !self.on {
            return Ok(None);
        }
        let waiting = waiting_edits(scope, now_ms, at)?;
        let owned: Vec<String> = scope.iter().map(|path| path.to_string()).collect();
        for mark in Markers::of(at.env).broken_in(&owned, now_ms) {
            let Some(failed_ms) = date_parse(&mark.checked_at) else { continue };
            if now_ms - failed_ms < BREAK_MS {
                if let Some(first) = waiting.first() {
                    return Ok(Some(first.clone()));
                }
            }
            if now_ms - failed_ms < BROKEN_HOLD_MS && !is_fixed(&mark, failed_at(&mark, failed_ms, at)) {
                return Ok(Some(json!({ "file": mark.file, "writer": mark.writer, "broken": mark.error })));
            }
        }
        self.one_turn(waiting, now_ms, at)
    }

    fn one_turn(&mut self, waiting: Vec<Value>, now_ms: i64, at: Place) -> io::Result<Option<Value>> {
        if matches!(self.turn, Turn::Unused) && !waiting.is_empty() {
            self.turn = Turn::Taking { edits: Vec::new(), free_since: None };
        }
        let Turn::Taking { edits, free_since } = &mut self.turn else { return Ok(None) };
        let key = |edit: &Value| (text(edit, "file").to_string(), text(edit, "writer").to_string());
        // Until the files are free, every edit that waits joins; from then on the turn is closed to later ones.
        if free_since.is_none() {
            *edits = waiting;
            let mut held = false;
            for edit in edits.iter() {
                held |= is_held(edit, now_ms, at)?;
            }
            if !held {
                *free_since = Some(now_ms);
            }
        } else {
            edits.retain(|edit| waiting.iter().any(|one| key(one) == key(edit)));
        }
        let first = edits.first().cloned().filter(|_| free_since.is_none_or(|since| now_ms - since < TURN_MS));
        if first.is_none() {
            self.turn = Turn::Used;
        }
        Ok(first)
    }
}
