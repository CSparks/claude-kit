//! Which edit calls of a writer have landed, noted as each does. The harness writes a call's answer to the transcript about a
//! tenth of a second later, when the next edit of the message is already judged, so the transcript cannot tell it.
//!
//! One record per writer under the slot folder's `landed-edits/`: a writer's calls land one after another.

use std::io;

use kit_base::jspath::{dirname, Style};
use serde_json::{json, Value};

use super::build_slot_dir::slot_dir;
use super::build_slot_store::read_rec;
use super::slot_write::write_record;
use super::write_window::{live_in, record_path, Place};

const FOLDER: &str = "landed-edits";
/// Far longer than the transcript lags, and than an edit waits for a build.
const KEPT_MS: i64 = 3_600_000;
/// More than the edits of one message.
const MOST_CALLS: usize = 200;

fn path_of(writer: &str, at: Place) -> String {
    record_path(FOLDER, "", writer, Place { cwd: &slot_dir(at.env), env: at.env })
}

fn calls_in(path: &str, now_ms: i64) -> Vec<String> {
    let record = read_rec(path).filter(|record| record["until"].as_i64().is_some_and(|until| until > now_ms));
    record.and_then(|record| Some(record["calls"].as_array()?.iter().filter_map(Value::as_str).map(str::to_string).collect())).unwrap_or_default()
}

/// Notes that the call `call` of `writer` landed.
pub fn note_landed(call: &str, writer: &str, now_ms: i64, at: Place) -> io::Result<()> {
    if call.is_empty() {
        return Ok(());
    }
    let path = path_of(writer, at);
    if !std::path::Path::new(&path).exists() {
        std::fs::create_dir_all(dirname(Style::native(), &path))?;
        // Drops the records of writers long gone.
        live_in(FOLDER, now_ms, at)?;
    }
    let mut calls = calls_in(&path, now_ms);
    calls.push(call.to_string());
    calls.drain(..calls.len().saturating_sub(MOST_CALLS));
    write_record(&slot_dir(at.env), &path, &json!({ "writer": writer, "calls": calls, "until": now_ms + KEPT_MS }))
}

/// Whether one of `calls` of `writer` is noted as landed.
pub fn any_landed(calls: &[String], writer: &str, now_ms: i64, at: Place) -> bool {
    !calls.is_empty() && calls_in(&path_of(writer, at), now_ms).iter().any(|noted| calls.contains(noted))
}

#[cfg(test)]
mod tests {
    use super::*;
    use kit_base::Env;

    #[test]
    fn a_landed_call_is_told_for_its_writer_until_it_lapses_and_old_records_go() {
        let dir = std::env::temp_dir().join(format!("kit-landed-{}", std::process::id()));
        let env = Env::from_pairs([("CLAUDE_KIT_BUILD_SLOT_DIR", dir.to_str().unwrap())]);
        let at = Place { cwd: "", env: &env };
        let (one, now) = (["c1".to_string()], 1_000);
        assert!(!any_landed(&one, "s|a", now, at));
        note_landed("c1", "s|a", now, at).unwrap();
        for more in 0..MOST_CALLS - 1 {
            note_landed(&format!("more{more}"), "s|a", now, at).unwrap();
        }
        assert!(any_landed(&one, "s|a", now, at) && !any_landed(&one, "s|b", now, at) && !any_landed(&["c2".to_string()], "s|a", now, at));
        assert!(!any_landed(&one, "s|a", now + KEPT_MS, at));
        note_landed("c2", "s|a", now, at).unwrap();
        assert!(!any_landed(&one, "s|a", now, at), "only the newest calls are kept");
        note_landed("c3", "s|b", now + KEPT_MS, at).unwrap();
        assert_eq!(std::fs::read_dir(dir.join(FOLDER)).unwrap().count(), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
