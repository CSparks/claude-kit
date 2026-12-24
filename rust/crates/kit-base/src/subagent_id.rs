//! Which subagent made a tool call, "" for the main thread.

use serde_json::Value;

use crate::jspath::{self, Style};
use crate::jstext;

fn sidechain_id(name: &str) -> Option<&str> {
    let head = name.get(..6)?;
    let tail = name.get(name.len().checked_sub(6)?..)?;
    let matches = head.eq_ignore_ascii_case("agent-") && tail.eq_ignore_ascii_case(".jsonl");
    matches.then(|| name.get(6..name.len() - 6)).flatten().filter(|id| !id.is_empty())
}

pub fn subagent_id(payload: &Value) -> String {
    let direct = ["agent_id", "agentId"]
        .iter()
        .filter_map(|key| payload.get(key)?.as_str())
        .map(jstext::trim)
        .find(|text| !text.is_empty());
    if let Some(id) = direct {
        return id.to_string();
    }
    let transcript = jspath::slashed(payload.get("transcript_path").and_then(Value::as_str).unwrap_or(""));
    sidechain_id(jspath::basename(Style::native(), &transcript)).unwrap_or("").to_string()
}
