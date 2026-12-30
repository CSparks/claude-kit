//! `builds --cancel <run id>` ends a queued or running run of the caller's own session. It leaves a note beside the run's
//! record (`run_end` of kit-broker); the process that carries the run out reads it and ends the command as its time limit
//! does. A run whose command is at a step that nothing may cut off is waited for, and the answer says how it ended.

use std::time::{Duration, Instant};

use kit_broker::builds::run_end;
use kit_store::command::{Answer, Call, MISUSED};

use crate::describe::{describe, missing, CANCELLED};
use crate::record::{locate, path_of, wait, Record};
use crate::run::MISSING;
use crate::writer::{named, session_of};

const END_WAIT: Duration = Duration::from_secs(30);
const ASK_EVERY: Duration = Duration::from_millis(250);
const FLAG: &str = "--cancel";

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
    let (root, began) = (record.text("root").to_string(), Instant::now());
    let mut last = record;
    loop {
        let left = END_WAIT.saturating_sub(began.elapsed());
        let will_end = run_end::ask_to_end(&path_of(&root, id), &writer).map_err(|why| format!("builds {FLAG}: the note for run {id} could not be written: {why}"))?;
        last = wait(&root, id, if will_end { left } else { ASK_EVERY.min(left) }).unwrap_or(last);
        if will_end || !last.is_running() || left.is_zero() {
            return Ok(last);
        }
    }
}

/// What came of asking the run to end, and the exit code that says so.
fn outcome(record: &Record) -> (String, i32) {
    let id = record.text("id");
    if record.is_running() {
        (format!("run {id} is NOT cancelled yet: its command has not ended, or is at a step that nothing may cut off (a publish that moves `current`).\n"), MISUSED)
    } else if record.text("status") == CANCELLED {
        (String::new(), 0)
    } else {
        (format!("run {id} was NOT cancelled: it came to its own end first.\n"), MISSING)
    }
}

pub fn answer(call: &Call, id: &str) -> Answer {
    match cancel(call, id) {
        Ok(record) => {
            let (came_of_it, code) = outcome(&record);
            Answer { stdout: format!("{came_of_it}{}\n", describe(&record, crate::now_ms())), stderr: String::new(), code }
        }
        Err(why) => Answer { stdout: String::new(), stderr: format!("{why}\n"), code: MISSING },
    }
}
