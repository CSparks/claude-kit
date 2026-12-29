//! Crates a subagent handed back without a passed check (KIT-T2543): noted at the hand-back, told once to the session's
//! coordinator. A note refuses nothing.

use serde_json::{json, Value};

use crate::turn_state::TurnStore;

const NOTES: &str = "unchecked-handbacks";

fn told_slot(session: &str) -> String {
    format!("{NOTES}-told-{session}")
}

/// Notes that `agent` handed back with `crates` unchecked, and why.
pub fn note(turns: &TurnStore, root: &str, session: &str, agent: &str, crates: &[String], why: &str) {
    turns.append_record(root, NOTES, &json!({ "session": session, "agent": agent, "crates": crates, "why": why }));
}

/// A line for each note of `session` not told before.
pub fn tell(turns: &TurnStore, root: &str, session: &str) -> Vec<String> {
    let notes: Vec<Value> = turns.read_records_containing(root, NOTES, session).into_iter().filter(|n| n["session"].as_str() == Some(session)).collect();
    let told = turns.read(root, &told_slot(session)).and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    if notes.len() <= told {
        return Vec::new();
    }
    turns.write(root, &Value::from(notes.len()), &told_slot(session));
    let text = |note: &Value| {
        let crates: Vec<&str> = note["crates"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        format!(
            "  UNCHECKED: agent {} handed back {} without a passed check ({}). Check before building on its report.",
            note["agent"].as_str().unwrap_or(""),
            crates.join(", "),
            note["why"].as_str().unwrap_or("")
        )
    };
    notes[told..].iter().map(text).collect()
}
