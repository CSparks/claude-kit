//! `builds --cancel <run id>` ends a queued or running run of the caller's own session. It leaves a note beside the run's
//! record; the process that carries the run out reads it and ends the command as its time limit does.

use std::time::Duration;

use kit_store::command::{Answer, Call, MISUSED};

use crate::describe::{describe, missing};
use crate::record::{locate, path_of, wait, Record};
use crate::run::MISSING;
use crate::writer::{named, session_of};

const END_WAIT: Duration = Duration::from_secs(30);
const FLAG: &str = "--cancel";

pub fn note_of(record_path: &str) -> String {
    format!("{record_path}.cancel")
}

/// The writer that asked for the run at `record_path` to end.
pub fn cancelled_by(record_path: &str) -> Option<String> {
    let note = std::fs::read_to_string(note_of(record_path)).ok()?;
    Some(note.trim().to_string()).filter(|writer| !writer.is_empty())
}

fn refusal(record: &Record, writer: &str) -> Option<String> {
    let id = record.text("id");
    let owner = session_of(record.text("writer"));
    if !record.is_running() {
        return Some(format!("run {id} already ended ({}); there is nothing to cancel", record.text("status")));
    }
    if owner.is_empty() {
        return Some(format!("run {id} names no session that started it, so nobody may cancel it"));
    }
    (owner != session_of(writer)).then(|| format!("run {id} was started by another session; only that session cancels it"))
}

fn cancel(call: &Call, id: &str) -> Result<Record, String> {
    let writer = named(FLAG, id, &call.env)?;
    let record = locate(&call.cwd, id, &call.env).map_err(|roots| missing(FLAG, id, &roots))?;
    if let Some(why) = refusal(&record, &writer) {
        return Err(format!("builds {FLAG}: {why}."));
    }
    let path = path_of(record.text("root"), id);
    std::fs::write(note_of(&path), writer).map_err(|why| format!("builds {FLAG}: the note for run {id} could not be written: {why}"))?;
    Ok(wait(record.text("root"), id, END_WAIT).unwrap_or(record))
}

pub fn answer(call: &Call, id: &str) -> Answer {
    match cancel(call, id) {
        Ok(record) => {
            let text = describe(&record, crate::now_ms());
            Answer { stdout: format!("{text}\n"), stderr: String::new(), code: if record.is_running() { MISUSED } else { 0 } }
        }
        Err(why) => Answer { stdout: String::new(), stderr: format!("{why}\n"), code: MISSING },
    }
}
