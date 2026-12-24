//! What stands for the answer when the check passed its limit or crashed (hooks/lib/hand-write-timeout.mjs): a call that
//! can write and that nothing judged is refused. Before the call it does not run; after it, a call whose comparison never
//! finished (its snapshot is still in turn state) goes to the hand-write ledger as unjudged, which holds its commit.

use hook_core::{Answer, Call};
use kit_base::paths;
use kit_store::exclusions::exclude_footer;
use kit_store::frameworks::hand_writes::{is_post_event, note_unjudged, snapshot_slot};
use serde_json::Value;

use crate::read_only_line::read_only_line;
use crate::tree::Tree;
use crate::{turns_of, CHECK_ID};

const UNREAD: &str = "Nothing about the call was read, so it may have run. A commit holding a source file changed since a snapshot left unfinished is refused until Edit or Write re-saves the file.";
const NOT_RECORDED: &str = "The tree was not recorded, so the call did not run. Run it again when the machine is less loaded.";
const RAN: &str = "The call ran. A commit holding a source file changed since it began is refused until Edit or Write re-saves the file.";

fn refusal(call: &Call, what: &str) -> Answer {
    Answer::refuse(format!(
        "\nHAND WRITE CHECK: this shell call could not be checked for hand-written source (check-id {CHECK_ID}): the check passed its time limit.\n  {what}\n{}",
        exclude_footer(CHECK_ID, &call.transcript())
    ))
}

pub fn at_limit(call: &Call) -> Answer {
    let root = paths::git_root(call.work_dir(), &call.env);
    if !paths::adopted(&root) {
        return Answer::pass();
    }
    let session = call.payload.session_id();
    if session.is_empty() {
        return refusal(call, UNREAD);
    }
    let turns = turns_of(call);
    let tree = Tree { call, turns: &turns, root: &root };
    let command = call.payload.command();
    if tree.is_inert(command) || read_only_line(command, &tree.inert_call()) {
        return Answer::pass();
    }
    if !is_post_event(call.payload.value()) {
        return refusal(call, NOT_RECORDED);
    }
    let call_id = match call.payload.tool_use_id() {
        "" => "call",
        id => id,
    };
    let slot = snapshot_slot(session, call_id);
    let Some(before) = turns.read(&root, &slot) else { return Answer::pass() };
    let ts = before.get("ts").and_then(Value::as_f64).map(|ts| ts as i64).filter(|&ts| ts != 0).unwrap_or(call.clock.now_ms);
    note_unjudged(&turns, &root, session, &slot, ts);
    refusal(call, RAN)
}
