//! While a crate is known not to compile, a writer waiting to edit the file its first error names goes before the queued
//! builds of that crate, those that asked earlier too (scripts/broker/fix-turn.mjs). One break has one turn of `FIX_TURN_MS`,
//! counted from the first reading at which no build refuses that edit. Its start is a file under `fix-turns/` of the slot
//! folder, shared by all waiting builds. A file changed since the failure is no longer the known break.

use std::io::{self, Write};
use std::time::{Duration, SystemTime};

use hook_file_rules::broken_crates::{Marker, Markers};
use kit_base::jspath::{self, Style};
use kit_base::local_files;
use kit_broker::slots::build_slot_dir::slot_dir;
use kit_broker::slots::build_write_hold::{build_hold_conflict, HoldContext};
use kit_broker::slots::queue_order::text;
use kit_broker::slots::slot_write::discard;
use kit_broker::slots::write_window::{blocking_windows, Place};
use kit_store::tool_writes::hash_of;
use serde_json::Value;

const FIX_TURN_MS: i64 = 90_000;
const KEPT: Duration = Duration::from_secs(24 * 60 * 60);

fn turns_dir(at: Place) -> String {
    jspath::join(Style::native(), &[&slot_dir(at.env), "fix-turns"])
}

fn turn_path(mark: &Marker, at: Place) -> String {
    let name = hash_of([&mark.crate_dir, &mark.since, &mark.file, &mark.hash].map(String::as_str).join("|").as_bytes());
    jspath::join(Style::native(), &[&turns_dir(at), &name])
}

fn drop_old_turns(at: Place) {
    for entry in local_files::entries(&turns_dir(at)).into_iter().flatten() {
        let changed = entry.metadata().and_then(|meta| meta.modified()).ok();
        if changed.and_then(|at| SystemTime::now().duration_since(at).ok()).is_some_and(|age| age > KEPT) {
            discard(&entry.path().to_string_lossy());
        }
    }
}

fn read_turn(path: &str) -> Option<i64> {
    local_files::read_text(path).ok()?.trim().parse().ok()
}

/// When the turn of this break began: written once, by whichever build sees the file free first.
fn turn_began(path: &str, now_ms: i64, at: Place) -> i64 {
    let made = std::fs::create_dir_all(turns_dir(at)).and_then(|()| std::fs::OpenOptions::new().write(true).create_new(true).open(path));
    match made.and_then(|mut file| file.write_all(now_ms.to_string().as_bytes())) {
        Ok(()) => {
            drop_old_turns(at);
            now_ms
        }
        Err(_) => read_turn(path).unwrap_or(now_ms),
    }
}

fn has_turn(mark: &Marker, fixer: &str, now_ms: i64, at: Place) -> io::Result<bool> {
    let path = turn_path(mark, at);
    let began = match read_turn(&path) {
        Some(began) => began,
        None => {
            // A file a compiler named is one it reads.
            let context = HoldContext { cwd: at.cwd, env: at.env, kit_root: "", now_ms, unreachable: &|_| false };
            if build_hold_conflict(&mark.file, fixer, None, context)?.is_some() {
                return Ok(true);
            }
            turn_began(&path, now_ms, at)
        }
    };
    Ok(now_ms - began < FIX_TURN_MS)
}

/// The window of another writer's edit that has its turn before a build of `scope`.
pub fn fix_turn_window(scope: &[&str], writer: &str, now_ms: i64, at: Place) -> io::Result<Option<Value>> {
    let waiting = blocking_windows(scope, writer, i64::MAX, now_ms, at)?;
    if waiting.is_empty() {
        return Ok(None);
    }
    let marks = Markers::of(at.env).read(now_ms);
    for window in waiting {
        let on_file = marks.iter().filter(|m| !m.hash.is_empty() && m.file.eq_ignore_ascii_case(text(&window, "file")));
        for mark in on_file {
            let same_bytes = local_files::read(&mark.file).is_ok_and(|bytes| hash_of(&bytes) == mark.hash);
            if same_bytes && has_turn(mark, text(&window, "writer"), now_ms, at)? {
                return Ok(Some(window));
            }
        }
    }
    Ok(None)
}
