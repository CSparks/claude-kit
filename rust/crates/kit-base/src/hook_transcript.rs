//! The transcript of the agent whose payload this is. A subagent's payload names the main session's transcript; its own
//! lines are in `<session>/subagents/agent-<id>.jsonl`. The result travels in the call's context.

use serde_json::Value;

use crate::jspath::{self, Style};
use crate::subagent_id::subagent_id;

fn is_sidechain_file(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name.len() > "agent-.jsonl".len() && name.starts_with("agent-") && name.ends_with(".jsonl")
}

pub fn agent_transcript(payload: &Value) -> String {
    let main = payload.get("transcript_path").and_then(Value::as_str).unwrap_or("");
    let id = subagent_id(payload);
    let slashed = jspath::slashed(main);
    if main.is_empty() || id.is_empty() || is_sidechain_file(jspath::basename(Style::native(), &slashed)) {
        return main.to_string();
    }
    let cut = main.len().checked_sub(6).filter(|&at| main.get(at..).is_some_and(|end| end.eq_ignore_ascii_case(".jsonl")));
    let session = &main[..cut.unwrap_or(main.len())];
    jspath::join(Style::native(), &[session, "subagents", &format!("agent-{id}.jsonl")])
}
