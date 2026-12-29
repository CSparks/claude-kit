//! Crates a subagent handed back without a passed check (KIT-T2543): noted at the hand-back, told once to the session's
//! coordinator, and then how each build still running at the hand-back ended. A note refuses nothing.

use std::fs;

use serde_json::{json, Value};

use crate::turn_state::TurnStore;

const NOTES: &str = "unchecked-handbacks";

fn told_slot(session: &str) -> String {
    format!("{NOTES}-told-{session}")
}

fn ended_slot(session: &str) -> String {
    format!("{NOTES}-ended-{session}")
}

/// Notes that `agent` handed back with `crates` unchecked, and why; `runs` are the record files of its builds still
/// running.
pub fn note(turns: &TurnStore, root: &str, session: &str, agent: &str, crates: &[String], why: &str, runs: &[String]) {
    turns.append_record(root, NOTES, &json!({ "session": session, "agent": agent, "crates": crates, "why": why, "runs": runs }));
}

fn strings(value: &Value) -> impl Iterator<Item = &str> {
    value.as_array().into_iter().flatten().filter_map(Value::as_str)
}

/// The line for a run that has ended, `None` while it runs or when its record is gone.
fn ended(agent: &str, file: &str) -> Option<String> {
    let record: Value = serde_json::from_slice(&fs::read(file).ok()?).ok()?;
    if record["status"] != "ended" {
        return None;
    }
    let result = if record["exit"].as_i64() == Some(0) { "PASSED" } else { "FAILED" };
    let id = record["id"].as_str().unwrap_or(file);
    Some(format!("  CHECK ENDED: the build agent {agent} left running {result} (`builds --result {id}`)."))
}

/// A line for each note of `session` not told before, and for each noted run that has ended since.
pub fn tell(turns: &TurnStore, root: &str, session: &str) -> Vec<String> {
    let notes: Vec<Value> = turns.read_records_containing(root, NOTES, session).into_iter().filter(|n| n["session"].as_str() == Some(session)).collect();
    let told = turns.read(root, &told_slot(session)).and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let text = |note: &Value| {
        let crates: Vec<&str> = strings(&note["crates"]).collect();
        format!(
            "  UNCHECKED: agent {} handed back {} without a passed check ({}). Check before building on its report.",
            note["agent"].as_str().unwrap_or(""),
            crates.join(", "),
            note["why"].as_str().unwrap_or("")
        )
    };
    let mut lines: Vec<String> = notes.iter().skip(told).map(text).collect();
    if notes.len() > told {
        turns.write(root, &Value::from(notes.len()), &told_slot(session));
    }
    let mut done: Vec<String> = turns.read(root, &ended_slot(session)).map_or_else(Vec::new, |v| strings(&v).map(str::to_string).collect());
    let before = done.len();
    for note in &notes {
        for file in strings(&note["runs"]) {
            if done.iter().any(|told| told == file) {
                continue;
            }
            if let Some(line) = ended(note["agent"].as_str().unwrap_or(""), file) {
                lines.push(line);
                done.push(file.to_string());
            }
        }
    }
    if done.len() > before {
        turns.write(root, &json!(done), &ended_slot(session));
    }
    lines
}
