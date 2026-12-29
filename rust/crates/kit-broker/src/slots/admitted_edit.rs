//! The mark of an edit the write guard let through and that has not landed yet. A build holds its cargo back for the marks
//! in its scope, its own writer's too.
//!
//! An edit writes its mark, then reads the build holds; a build writes its hold, then reads the marks. One of the two always
//! sees the other. An edit that finds a hold drops its mark before it waits, so the two never wait for each other.
//!
//! Marks live as `<hash>.json` under the slot folder's `admitted/`, apart from the edit windows, which the runner under
//! scripts/broker reads. A mark goes when its edit lands, fails or is refused by any check. One nobody drops, of an edit
//! denied at a prompt or of a session that died, lapses after `MARK_S`.

use std::io;

use serde_json::{json, Value};

use super::build_slot_dir::slot_dir;
use super::build_slot_store::{names_in, read_rec};
use super::iso_time::iso_string;
use super::slot_write::{discard, write_record};
use super::tree_hold::{covered, Tree, RECURSIVE, TREE};
use super::write_window::{live_in, normalized, record_path, Place};

/// Longer than all but 2 in 1000 edits take from their call to their result.
pub const MARK_S: i64 = 120;
pub const ADMITTED: &str = "admitted";
const FOLDER: &str = "admitted";

/// Marks `writer`'s edit of `file` as let through at `now_ms`.
pub fn mark(file: &str, writer: &str, now_ms: i64, at: Place) -> io::Result<()> {
    let path = record_path(FOLDER, file, writer, at);
    let record = json!({
        "file": normalized(file, at), "writer": writer, "kind": ADMITTED, "ts": iso_string(now_ms), "begun": now_ms, "until": now_ms + MARK_S * 1000,
    });
    let dir = slot_dir(at.env);
    // The folder is there from the first edit on.
    write_record(&dir, &path, &record).or_else(|_| {
        std::fs::create_dir_all(kit_base::jspath::dirname(kit_base::jspath::Style::native(), &path))?;
        write_record(&dir, &path, &record)
    })
}

/// Marks the tree a shell call of `writer` is about to rewrite; `call` names it for [`unmark_call`].
pub fn mark_tree(tree: &Tree, writer: &str, call: &str, now_ms: i64, at: Place) -> io::Result<()> {
    let path = record_path(FOLDER, &tree.root, &format!("{writer}|{call}"), at);
    let record = json!({
        "file": normalized(&tree.root, at), "writer": writer, "kind": ADMITTED, "ts": iso_string(now_ms), "begun": now_ms,
        "until": now_ms + MARK_S * 1000, TREE: true, RECURSIVE: tree.recursive, "call": call,
    });
    let dir = slot_dir(at.env);
    std::fs::create_dir_all(kit_base::jspath::dirname(kit_base::jspath::Style::native(), &path))?;
    write_record(&dir, &path, &record)
}

/// The name the tree marks of a message's edits go by, apart from a shell call's.
pub fn message_mark(message: &str) -> String {
    format!("message:{message}")
}

/// Whether `mark` is one of those.
pub fn is_message_mark(mark: &Value) -> bool {
    mark["call"].as_str().is_some_and(|call| call.starts_with("message:"))
}

/// The shell call ended, or the message's last edit is answered: its marks go.
pub fn unmark_call(call: &str, at: Place) {
    let dir = kit_base::jspath::join(kit_base::jspath::Style::native(), &[&slot_dir(at.env), FOLDER]);
    if call.is_empty() || !std::path::Path::new(&dir).is_dir() {
        return;
    }
    for name in names_in(&dir).unwrap_or_default() {
        let path = kit_base::jspath::join(kit_base::jspath::Style::native(), &[&dir, &name]);
        if read_rec(&path).is_some_and(|mark| mark["call"].as_str() == Some(call)) {
            discard(&path);
        }
    }
}

/// The edit landed, was refused, or waits.
pub fn unmark(file: &str, writer: &str, at: Place) {
    let path = record_path(FOLDER, file, writer, at);
    if std::path::Path::new(&path).exists() {
        discard(&path);
    }
}

/// Whether the mark of `writer`'s edit of `file` stands at `now_ms`.
pub fn is_marked(file: &str, writer: &str, now_ms: i64, at: Place) -> bool {
    read_rec(&record_path(FOLDER, file, writer, at)).is_some_and(|mark| mark["until"].as_i64().is_some_and(|until| until > now_ms))
}

/// The files of `writer`'s edits that are let through and not landed at `now_ms`.
pub fn files_marked_by(writer: &str, now_ms: i64, at: Place) -> io::Result<Vec<String>> {
    let marks = live_in(FOLDER, now_ms, at)?.into_iter().filter(|mark| mark["writer"].as_str() == Some(writer) && mark[TREE] != true);
    Ok(marks.filter_map(|mark| mark["file"].as_str().map(str::to_string)).collect())
}

/// The marks in `scope` that stand at `now_ms`.
pub fn marks_in(scope: &[&str], now_ms: i64, at: Place) -> io::Result<Vec<Value>> {
    Ok(live_in(FOLDER, now_ms, at)?.into_iter().filter(|mark| covered(mark, scope, at.env)).collect())
}
