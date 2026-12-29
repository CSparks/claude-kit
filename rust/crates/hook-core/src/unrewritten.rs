//! Auto mode reviews a call before any hook sees it and refuses one a hook changed, with every other call of the same
//! response. Under it no changed input leaves: the call is refused with the fields to send, which then pass unchanged.

use kit_base::{jsjson, jstext};
use serde_json::{Map, Value};

use crate::outcome::{Outcome, PASSED, REFUSED};
use crate::payload::{Event, Payload};

const AUTO: &str = "auto";

/// `merged` as it may be answered to a call of `payload`.
pub fn under_auto(payload: &Payload, event: Event, merged: Outcome) -> Outcome {
    if event != Event::PreToolUse || payload.permission_mode() != AUTO || merged.status != PASSED {
        return merged;
    }
    let Ok(Value::Object(mut document)) = jsjson::parse(&merged.stdout) else { return merged };
    let Some(output) = document.get_mut("hookSpecificOutput").and_then(Value::as_object_mut) else { return merged };
    let Some(Value::Object(updated)) = output.remove("updatedInput") else { return merged };
    let input = payload.tool_input();
    let changed: Map<String, Value> = updated.into_iter().filter(|(key, value)| input.get(key) != Some(value)).collect();
    if changed.is_empty() {
        return Outcome { stdout: jstext::to_json(&Value::Object(document)), ..merged };
    }
    let context = output.get("additionalContext").and_then(Value::as_str).unwrap_or("");
    let stderr = format!(
        "NOT RUN, nothing to ticket (KIT-T2532): the kit needs these fields of the call changed, and auto mode refuses a call \
         a hook changes. Send it again with exactly these; it then passes as sent:\n{}\n{context}",
        jstext::to_json(&Value::Object(changed))
    );
    Outcome { status: REFUSED, stderr, stdout: String::new() }
}
