//! The place of an edit refused at the wait limit: when its writer first asked. It holds no build by itself; the next
//! window of that file and writer begins then, so a resend is judged by the first ask. It lasts `PLACE_S` from the latest
//! refusal, and goes when the edit lands or is withdrawn. Records live in `edit-places/` of the build-slot directory.

use std::io;

use kit_base::jstext;
use serde_json::{json, Value};

use super::build_slot_store::read_rec;
use super::write_window::{live_in, normalized, record_path, Place};

/// How long a writer may take to send a refused edit again.
pub const PLACE_S: u64 = 900;
const MS_PER_SECOND: i64 = 1000;
const FOLDER: &str = "edit-places";

/// Keeps the first ask `begun` of `writer`'s edit of `file`, which was refused or still waits at `now_ms`.
pub(super) fn keep(file: &str, writer: &str, begun: f64, now_ms: i64, at: Place) -> io::Result<()> {
    // Sweeps the lapsed places and makes the folder.
    live_in(FOLDER, now_ms, at)?;
    let until = now_ms + PLACE_S as i64 * MS_PER_SECOND;
    let rec = json!({ "file": normalized(file, at), "writer": writer, "begun": begun, "until": until });
    std::fs::write(record_path(FOLDER, file, writer, at), jstext::to_json(&rec))
}

/// When the place of `writer`'s edit of `file` was taken, `None` when it keeps none.
pub(super) fn first_ask(file: &str, writer: &str, now_ms: i64, at: Place) -> Option<f64> {
    let rec = read_rec(&record_path(FOLDER, file, writer, at))?;
    let live = rec.get("until").and_then(Value::as_i64).is_some_and(|until| until > now_ms);
    rec.get("begun").and_then(Value::as_f64).filter(|_| live)
}

pub(super) fn forget(file: &str, writer: &str, at: Place) {
    // One that cannot be removed lapses by its own time.
    let _ = std::fs::remove_file(record_path(FOLDER, file, writer, at));
}
