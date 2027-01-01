//! PostToolUse and PostToolUseFailure (Write|Edit): records the file an edit tool just wrote, with the hash of its
//! content, in the accepted-writes ledger (hooks/tool-write-record.mjs). A landed or failed edit ends its in-flight
//! hold, and a landed one is noted for the write guard. Never refuses. It runs on every edit: it is the ledger's confirmation.
//! It starts nothing, save the edit that finds the ledger outgrown and compacts it, which asks git what is uncommitted.

mod unmarked;

use std::path::Path;

use hook_core::{Answer, Call, Check, Event, Verdict};
use hook_file_rules::message_file_owner::record_file_write;
use hook_file_rules::unreachable_source::is_unreachable_source;
use kit_base::jspath::{self, Style};
use kit_base::local_path::is_local;
use kit_base::paths;
use kit_broker::slots::admitted_edit::{message_mark, unmark_call};
use kit_broker::slots::build_write_hold::{note_edit_landed, HoldContext};
use kit_broker::slots::landed_edits::note_landed;
use kit_broker::slots::write_window::Place;
use kit_shell::judges::shell_snapshot::content_hash_of;
use kit_store::frameworks::turn_writes::repo_relative;
use kit_store::subagent_transcript::message_edits;
use kit_store::tickets::tool_write_compact::compact_tool_writes;
use kit_store::tool_writes::{holds_input, record_predicted_write, record_tool_write, writer_id};
use serde_json::Value;
use tree_changes::turns_of;

use crate::unmarked::log_if_unmarked;

pub const CHECK: &dyn Check = &ToolWriteRecord;

pub struct ToolWriteRecord;

impl Check for ToolWriteRecord {
    fn name(&self) -> &'static str {
        "tool-write-record"
    }

    fn check_id(&self) -> &'static str {
        "write-ledger"
    }

    fn run(&self, call: &Call) -> Verdict {
        let file = call.payload.file_path();
        if file.is_empty() {
            return Ok(Answer::pass());
        }
        Ok(record(call, file))
    }
}

/// The mark on the crates of a message's edits goes with its last one (KIT-T2592). They run one after another, so those sent
/// before this one are answered, whether or not the transcript holds their answers yet.
fn end_message_mark(call: &Call) {
    let Some(edits) = message_edits(&call.transcript(), call.payload.tool_use_id()) else { return };
    if edits.later.is_empty() {
        unmark_call(&message_mark(&edits.message), Place { cwd: &call.cwd, env: &call.env });
    }
}

fn record(call: &Call, file: &str) -> Answer {
    let abs = jspath::resolve(Style::native(), &call.cwd, &[file]);
    if !is_local(&abs, Style::native()) {
        return Answer::pass();
    }
    let root = paths::git_root_of_file(&abs, &call.env);
    let session = call.payload.session_id();
    let writer = writer_id(session, &call.agent());
    let adopted = !root.is_empty() && paths::adopted(&root);
    let at = HoldContext { cwd: &call.cwd, env: &call.env, kit_root: &call.kit_root, now_ms: call.clock.now_ms, unreachable: &is_unreachable_source };
    // A window that cannot be shortened lapses on its own.
    let ended = || {
        drop(note_edit_landed(&abs, &writer, at));
        end_message_mark(call);
    };
    let landed = || {
        // Without the note the next edit of the message goes by the transcript.
        drop(note_landed(call.payload.tool_use_id(), &writer, call.clock.now_ms, Place { cwd: &call.cwd, env: &call.env }));
        ended();
    };
    if call.event() == Event::PostToolUseFailure {
        if !session.is_empty() {
            ended();
        }
        return Answer::pass();
    }
    let turns = turns_of(call);
    if !adopted {
        record_file_write(&turns, file, &content_hash_of("", &abs), &writer, &call.cwd);
        if !root.is_empty() && !session.is_empty() {
            landed();
        }
        return Answer::pass();
    }
    let rel = repo_relative(&abs, &call.env);
    if !rel.is_empty() {
        let input = Value::Object(call.payload.tool_input().clone());
        // A created file holds the Write's content alone, so its prediction is made here too: a check ended at its
        // time limit made none.
        let created = call.payload.tool_name() == "Write" && call.payload.tool_response().and_then(|r| r.get("type")).and_then(Value::as_str) == Some("create");
        if created {
            record_predicted_write(&turns, &root, &rel, Path::new(&abs), &input, &writer, call.clock.now_ms, &call.env);
        }
        let foreign = !holds_input(Path::new(&abs), &input);
        record_tool_write(&turns, &root, &rel, &content_hash_of(&root, &rel), call.clock.now_ms, &writer, foreign);
        compact_tool_writes(&turns, &root, call.clock.now_ms, &call.env);
    }
    if session.is_empty() {
        return Answer::pass();
    }
    let answer = if rel.is_empty() { Answer::pass() } else { log_if_unmarked(call, &root, &rel, &abs, &writer, at) };
    landed();
    answer
}
