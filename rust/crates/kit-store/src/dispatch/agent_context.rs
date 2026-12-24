//! The waste measure of an agent's context and the handoff that retires a wasteful agent (hooks/lib/agent-context.mjs).
//! Size alone never flags an agent.

use std::sync::LazyLock;

use kit_base::Env;
use regex::Regex;
use serde_json::Value;

use super::context_breakdown::{waste_of, Breakdown, Collapse};
use super::ticket_store::{Project, TicketNotes};
use super::{js_string, slice16, string_or_empty, truthy, Row, JS_SPACE};

pub const WASTE_RETIRE_SHARE: f64 = 0.5;
pub const WASTE_MIN_TOKENS: u64 = 5000;
const HANDOFF_LABELS: [&str; 4] = ["Jobs", "State", "Next", "Files"];
const ID_PREFIX_CHARS: usize = 8;

static HANDOFF_HEAD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?im)^[ \t]*(?:#{1,6}[ \t]*|\*\*)?Handoff(?-u:\b)[^\n]*").expect("fixed pattern"));
static AGENT_ID_TOKEN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)(?-u:\b)[0-9a-f]{8,}(?-u:\b)").expect("fixed pattern"));
static LABELS: LazyLock<[Regex; 4]> = LazyLock::new(|| {
    HANDOFF_LABELS.map(|label| Regex::new(&format!(r"(?i)(?:^|[{JS_SPACE}*.;]){label}\**[ \t]*:")).expect("fixed pattern"))
});

fn transcript_of(row: &Row) -> String {
    let transcript = string_or_empty(row.get("transcript"));
    if transcript.is_empty() {
        string_or_empty(row.get("outputFile"))
    } else {
        transcript
    }
}

/// The context size the roster row or its live output names.
pub fn context_tokens(row: &Row) -> Option<f64> {
    todo!()
}

pub fn waste_report(row: &Row, env: &Env, collapse: Collapse) -> Option<Breakdown> {
    waste_of(&transcript_of(row), env, collapse)
}

fn flagged(waste: &Breakdown) -> bool {
    waste.garbage > WASTE_RETIRE_SHARE && waste.avoidable_tokens >= WASTE_MIN_TOKENS
}

/// The rows whose waste share is flagged, each with its measurement.
pub fn over_waste<'a>(rows: &'a [Row], env: &Env, collapse: Collapse) -> Vec<(&'a Row, Breakdown)> {
    rows.iter().filter_map(|row| waste_report(row, env, collapse).filter(flagged).map(|waste| (row, waste))).collect()
}

fn id_of(row: &Row) -> String {
    row.get("id").map(js_string).unwrap_or_else(|| "undefined".to_string())
}

/// The SendMessage text that asks a retiring agent for its handoff.
pub fn handoff_request(row: &Row) -> String {
    let tickets = match row.get("tickets").filter(|t| truthy(Some(t))) {
        Some(Value::Array(items)) => items.iter().map(|t| if t.is_null() { String::new() } else { js_string(t) }).collect::<Vec<_>>().join(", "),
        _ => "your ticket".to_string(),
    };
    format!("[write-handoff] Write a \"Handoff {}\" block in the Notes of {tickets} with the labelled lines Jobs:, State:, Next:, Files: (job ids, state, next steps, file pointers), then stop.", id_of(row))
}

/// Empty for an agent with no flagged waste, else the one-line flag orient and the guards print.
pub fn waste_flag(row: &Row, env: &Env, collapse: Collapse) -> String {
    todo!()
}

/// `complete` of every Handoff block whose heading carries the agent's id or no agent id at all.
fn mine_heads(notes: &str, agent_id: &str) -> Vec<bool> {
    let prefix = slice16(agent_id, 0, ID_PREFIX_CHARS);
    let heads: Vec<regex::Match> = HANDOFF_HEAD.find_iter(notes).collect();
    heads
        .iter()
        .enumerate()
        .filter(|(_, head)| head.as_str().contains(&prefix) || !AGENT_ID_TOKEN.is_match(head.as_str()))
        .map(|(i, head)| {
            let end = heads.get(i + 1).map_or(notes.len(), |next| next.start());
            let block = &notes[head.start()..end];
            LABELS.iter().all(|label| label.is_match(block))
        })
        .collect()
}

pub fn has_handoff(notes: &str, agent_id: &str) -> bool {
    mine_heads(notes, agent_id).contains(&true)
}

pub fn handoff_count(notes: &str, agent_id: &str) -> usize {
    mine_heads(notes, agent_id).len()
}

/// Flagged writer rows owning a todo or doing ticket whose handoff is not in the ticket Notes yet.
pub fn missing_handoffs<'a>(root: &str, rows: &'a [Row], tickets: &[String], table: &[Project], env: &Env, collapse: Collapse, notes: TicketNotes) -> Vec<&'a Row> {
    todo!()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const FULL: &str = "Handoff a1b2c3d4e5\nJobs: none\nState: x\n- Next: y\nFiles: z\n";

    #[test]
    fn a_handoff_counts_for_its_agent_or_an_unnamed_heading() {
        assert!(has_handoff(FULL, "a1b2c3d4e5"));
        assert!(!has_handoff(FULL, "ffffffff00"));
        assert!(has_handoff(&FULL.replace(" a1b2c3d4e5", ""), "ffffffff00"));
        let partial = "## Handoff\nJobs: a\nState: b\n";
        assert!(!has_handoff(partial, "a1"));
        assert_eq!(handoff_count(partial, "a1"), 1);
        assert_eq!(handoff_count("no block, Handoffs later", "a1"), 0);
    }

    #[test]
    fn the_request_names_the_tickets() {
        let row = |value: serde_json::Value| value.as_object().cloned().expect("object");
        assert!(handoff_request(&row(json!({ "id": "a1", "tickets": ["K-T1", "K-T2"] }))).contains("\"Handoff a1\" block in the Notes of K-T1, K-T2 with"));
        assert!(handoff_request(&row(json!({ "id": "a1" }))).contains("Notes of your ticket with"));
    }
}
