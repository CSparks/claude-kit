//! The line a command that ran instead of being refused gets (KIT-D239), once per check, agent and turn.

use hook_core::{Answer, Call};
use serde_json::{json, Value};

use crate::turns_of;

/// The slot capture-prompt stamps with each prompt: its time tells one turn from the next.
const PROMPT_SLOT: &str = "request-capture";

/// A pass carrying `line`, or a silent one when this agent has read it for `check` in this turn.
pub fn read_note(call: &Call, root: &str, check: &str, line: &str) -> Answer {
    let turns = turns_of(call);
    let slot = format!("read-note-{}", call.payload.session_id());
    let turn = turns.read(root, PROMPT_SLOT).map_or(Value::Null, |prompt| prompt["ts"].clone());
    let mut told = turns.read(root, &slot).filter(|state| state["turn"] == turn).and_then(|state| state["told"].as_array().cloned()).unwrap_or_default();
    let heard = Value::from(format!("{}|{check}", call.payload.text("agent_id")));
    if told.contains(&heard) {
        return Answer::pass();
    }
    told.push(heard);
    turns.write(root, &json!({ "turn": turn, "told": told }), &slot);
    Answer::pass().context(line)
}
