//! `q gates reply --draft <file>`: every Stop check that judges what a closing reply says.

use hook_core::Check;
use kit_store::command::Answer;
use serde_json::json;

use crate::judge::{event, refusal, verdicts, warnings};
use crate::place::{current_transcript, project_at, session_of};
use crate::{failed, refused, Dry, TRANSCRIPT};

/// In the order their results are printed.
pub const REPLY_CHECKS: [&dyn Check; 9] = [
    hook_prose_ask_gate::CHECK,
    hook_land_alert::CHECK,
    hook_flush::CHECK,
    hook_request_gate::CHECK,
    hook_open_fault_dispatch::CHECK,
    hook_bare_id_gate::CHECK,
    hook_red_test_dispatch::CHECK,
    hook_process_failure_dispatch::CHECK,
    hook_closing_reply_gate::CHECK,
];

/// The Stop checks and riders that judge something else than the reply's text. A Stop check on neither list fails this
/// crate's test, so none is ever missing here in silence.
pub const NOT_OF_THE_REPLY: [&str; 13] = [
    "housekeeping",
    "sync-data",
    "question-brief-audit",
    "framework-drift-stop",
    "code-graph",
    "hydrate-cache",
    "kit-bug-dispatch-gate",
    "successor-gate",
    "orphan-reaper",
    "progress",
    "web-ui-ensure",
    "asked-gate",
    "idle-stop-gate",
];

/// These read the turn, so without a transcript they judge nothing.
const TURN_CHECKS: [&str; 4] = ["land-alert", "flush", "request-gate", "open-fault-dispatch"];

pub fn missing_store(dir: &str) -> String {
    format!("NOTE: no project store at {dir}: each check ran as its live hook does there, so one that needs a project store judged nothing. Run from the project's directory, or add --root <project dir>, to judge a project.\n")
}

pub fn draft(dry: &Dry, file: &str, transcript: &str) -> Answer {
    let reply = match dry.text(file) {
        Ok(reply) => reply,
        Err(why) => return failed(format!("q gates reply --draft: cannot read {file} ({why})")),
    };
    if reply.trim().is_empty() {
        return failed("q gates reply --draft: the file holds no reply text".to_string());
    }
    let transcript = if transcript.is_empty() { current_transcript(&dry.env, &dry.dir) } else { transcript.to_string() };
    let mut payload = json!({
        "hook_event_name": "Stop",
        "session_id": "dry-run",
        "cwd": dry.dir,
        "stop_hook_active": false,
        "last_assistant_message": reply,
    });
    if !transcript.is_empty() {
        payload["session_id"] = json!(session_of(&transcript));
        payload["transcript_path"] = json!(transcript);
    }
    let run = match event(dry, &dry.dir, payload, &[]) {
        Ok(call) => verdicts(&REPLY_CHECKS, &call),
        Err(why) => return failed(format!("q gates reply --draft: {why}")),
    };
    let mut out = if project_at(&dry.env, &dry.dir).is_none() { missing_store(&dry.dir) } else { String::new() };
    out += &if transcript.is_empty() {
        format!("NOTE: no session transcript found for {}: {} read the turn and judged nothing. Pass {TRANSCRIPT} <file> to judge them.\n", dry.dir, TURN_CHECKS.join(", "))
    } else {
        format!("NOTE: the turn was read from {transcript}; pass {TRANSCRIPT} <file> to judge another session.\n")
    };
    if !run.blocks.is_empty() {
        return refused(out + &refusal("reply", &run.blocks) + &warnings(&run.notes));
    }
    Answer { stdout: out + "PASS: every Stop check accepts this reply.\n" + &warnings(&run.notes), ..Answer::default() }
}
