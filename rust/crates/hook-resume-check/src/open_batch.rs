//! A message is delivered between tool calls and drops the calls still waiting, so one sent while the recipient's
//! edits are out can leave a change half made. Such a message is held back until they are in (KIT-T2531).

use std::collections::BTreeMap;
use std::path::Path;

use hook_core::Call;
use kit_broker::build_globs::is_build_input;
use kit_broker::slots::admitted_edit::files_marked_by;
use kit_broker::slots::write_window::Place;
use kit_store::subagent_transcript::tail_text;
use kit_store::tickets::js_text::date_parse;
use kit_store::tool_writes::writer_id;
use serde_json::Value;

use crate::kept;

const TAIL_BYTES: u64 = 512 * 1024;
/// What the main session writes in the time an edit counts as out.
const SESSION_TAIL_BYTES: u64 = 4 * 1024 * 1024;
/// An edit unanswered for longer is a dead or hung agent's, not a batch a message could cut.
const OPEN_FOR_MS: i64 = 10 * 60 * 1000;

fn name_of(path: &str) -> String {
    path.replace('\\', "/").rsplit('/').next().unwrap_or("").to_string()
}

/// Whether `path` is a file of a crate, outside its build folder: a message cutting the edits of anything else leaves no
/// build broken.
fn of_a_crate(path: &str) -> bool {
    if !is_build_input(path) {
        return false;
    }
    let path = Path::new(path);
    let root = path.ancestors().skip(1).find(|dir| dir.join("Cargo.toml").exists());
    root.and_then(|root| path.strip_prefix(root).ok()).is_some_and(|below| !below.starts_with("target"))
}

/// The files of `agent`'s edits the write guard has let through and that have not landed: known before the transcript
/// shows the call.
fn landing(call: &Call, agent: &str) -> Vec<String> {
    let writer = writer_id(call.payload.session_id(), agent);
    let marked = files_marked_by(&writer, call.clock.now_ms, Place { cwd: &call.cwd, env: &call.env });
    marked.unwrap_or_default().iter().filter(|file| of_a_crate(file)).map(|file| name_of(file)).collect()
}

/// Where the transcript of a subagent of this session is, written or not.
pub(crate) fn agent_file(call: &Call, agent: &str) -> Option<String> {
    let session = call.payload.text("transcript_path").strip_suffix(".jsonl")?;
    Some(format!("{session}/subagents/agent-{agent}.jsonl"))
}

/// The files `agent`'s edits are still out for, in the order sent; none when it is not a subagent of this session.
fn open_edits(call: &Call, agent: &str) -> Vec<String> {
    let Some(file) = agent_file(call, agent) else { return Vec::new() };
    let Ok(tail) = tail_text(&file, TAIL_BYTES) else { return Vec::new() };
    let mut out: BTreeMap<usize, (String, String)> = BTreeMap::new();
    let rows = tail.lines().filter_map(|line| serde_json::from_str::<Value>(line).ok());
    for (at, row) in rows.enumerate() {
        let sent = row["timestamp"].as_str().and_then(date_parse).unwrap_or(0);
        for block in row["message"]["content"].as_array().into_iter().flatten() {
            let text = |value: &Value| value.as_str().unwrap_or("").to_string();
            if block["type"] == "tool_result" {
                out.retain(|_, (id, _)| *id != text(&block["tool_use_id"]));
            } else if block["type"] == "tool_use" && matches!(block["name"].as_str(), Some("Edit" | "Write")) && call.clock.now_ms - sent < OPEN_FOR_MS {
                let file = text(&block["input"]["file_path"]);
                if of_a_crate(&file) {
                    out.insert(at * 1000 + out.len(), (text(&block["id"]), name_of(&file)));
                }
            }
        }
    }
    out.into_values().map(|(_, name)| name).collect()
}

/// Whether the session was told that `agent` ended, after the last call it made. A killed agent can leave an edit or its
/// mark behind, and the message is what brings it back.
pub(crate) fn has_ended(call: &Call, agent: &str) -> bool {
    let path = call.payload.text("transcript_path");
    let Some(file) = agent_file(call, agent) else { return false };
    let at = |row: &Value| row["timestamp"].as_str().and_then(date_parse).unwrap_or(0);
    let newest = |file: &str, most: u64, holds: &str, is_it: &dyn Fn(&Value) -> bool| {
        let tail = tail_text(file, most).unwrap_or_default();
        let rows = tail.lines().rev().filter(|line| line.contains(holds)).filter_map(|line| serde_json::from_str::<Value>(line).ok());
        rows.filter(|row| is_it(row)).map(|row| at(&row)).next()
    };
    let id = format!("<task-id>{agent}</task-id>");
    let is_notice = |row: &Value| row["type"] == "queue-operation" && row["operation"] == "enqueue" && row["content"].as_str().is_some_and(|text| text.contains(&id) && text.contains("<status>"));
    let is_call = |row: &Value| row["message"]["content"].as_array().is_some_and(|blocks| blocks.iter().any(|block| block["type"] == "tool_use"));
    let Some(ended) = newest(path, SESSION_TAIL_BYTES, &id, &is_notice) else { return false };
    newest(&file, TAIL_BYTES, "tool_use", &is_call).is_none_or(|last| last <= ended)
}

/// Why the message `text` to `agent` waits, when it would cut a batch. It is kept for the agent then; one that is no text or
/// cannot be stored has to be sent again.
pub(crate) fn held_back(call: &Call, agent: &str, text: &str) -> Option<String> {
    let mut files = open_edits(call, agent);
    let unseen: Vec<String> = landing(call, agent).into_iter().filter(|name| !files.contains(name)).collect();
    files.extend(unseen);
    if files.is_empty() || has_ended(call, agent) {
        return None;
    }
    let why = format!("{agent} has {} edit(s) sent and not yet in ({}). A message now drops the ones still waiting and can leave the crate half changed.", files.len(), files.join(", "));
    Some(if kept::keep(call, agent, text) {
        format!(
            "KEPT, NOT LOST: {why} The message is kept and reaches {agent} by itself when its next tool round ends, or at its \
             hand-back (KIT-T2667). Do not send it again. If {agent} is stopped before that, it gets it when it is resumed; \
             TaskStop is not affected."
        )
    } else {
        format!("NOT SENT: {why} Send it again once they are in; TaskStop is not affected.")
    })
}
