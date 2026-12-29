//! A message is delivered between tool calls and drops the calls still waiting, so one sent while the recipient's
//! edits are out can leave a change half made. Such a message is held back until they are in (KIT-T2531).

use std::collections::BTreeMap;

use hook_core::Call;
use kit_store::subagent_transcript::tail_text;
use kit_store::tickets::js_text::date_parse;
use serde_json::Value;

const TAIL_BYTES: u64 = 512 * 1024;
/// An edit unanswered for longer is a dead or hung agent's, not a batch a message could cut.
const OPEN_FOR_MS: i64 = 10 * 60 * 1000;

/// The files `agent`'s edits are still out for, in the order sent; none when it is not a subagent of this session.
fn open_edits(call: &Call, agent: &str) -> Vec<String> {
    let session = call.payload.text("transcript_path");
    let Some(session) = session.strip_suffix(".jsonl") else { return Vec::new() };
    let Ok(tail) = tail_text(&format!("{session}/subagents/agent-{agent}.jsonl"), TAIL_BYTES) else { return Vec::new() };
    let mut out: BTreeMap<usize, (String, String)> = BTreeMap::new();
    let rows = tail.lines().filter_map(|line| serde_json::from_str::<Value>(line).ok());
    for (at, row) in rows.enumerate() {
        let sent = row["timestamp"].as_str().and_then(date_parse).unwrap_or(0);
        for block in row["message"]["content"].as_array().into_iter().flatten() {
            let text = |value: &Value| value.as_str().unwrap_or("").to_string();
            if block["type"] == "tool_result" {
                out.retain(|_, (id, _)| *id != text(&block["tool_use_id"]));
            } else if block["type"] == "tool_use" && matches!(block["name"].as_str(), Some("Edit" | "Write")) && call.clock.now_ms - sent < OPEN_FOR_MS {
                let path = text(&block["input"]["file_path"]).replace('\\', "/");
                let name = path.rsplit('/').next().unwrap_or("").to_string();
                out.insert(at * 1000 + out.len(), (text(&block["id"]), name));
            }
        }
    }
    out.into_values().map(|(_, name)| name).collect()
}

/// Why the message to `agent` waits, when it would cut a batch.
pub(crate) fn held_back(call: &Call, agent: &str) -> Option<String> {
    let files = open_edits(call, agent);
    if files.is_empty() {
        return None;
    }
    Some(format!(
        "NOT SENT: {agent} has {} edit(s) sent and not yet in ({}). A message now drops the ones still waiting and can \
         leave the crate half changed. Send it again once they are in; TaskStop is not affected.",
        files.len(),
        files.join(", ")
    ))
}
