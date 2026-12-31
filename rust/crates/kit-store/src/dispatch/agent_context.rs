//! The waste measure of an agent's context and the handoff that retires a wasteful agent (hooks/lib/agent-context.mjs).
//! Size alone never flags an agent.

use std::sync::LazyLock;

use kit_base::{jstext, Env};
use regex::Regex;
use serde_json::Value;

use super::context_breakdown::{breakdown_line, waste_of, Breakdown, Collapse};
use super::ticket_store::{owned_tickets, ticket_meta, ticket_store, TicketNotes};
use super::waste_cache::{thousands, PERCENT};
use super::{js_string, slice16, string_or_empty, truthy, Row, JS_SPACE};
use crate::frameworks::agent_outcome::last_context_tokens;
use crate::frameworks::cap_routing::Project;
use crate::frameworks::dispatch_readonly::read_only_row;
use crate::agent_files::spread;
use crate::subagent_transcript::{checked_output, claude_home};
use crate::tickets::model_tag::Definitions;

const NAMED_LINES: usize = 3;
pub const WASTE_RETIRE_SHARE: f64 = 0.5;
pub const WASTE_MIN_TOKENS: u64 = 5000;
const HANDOFF_LABELS: [&str; 4] = ["Jobs", "State", "Next", "Files"];
const ID_PREFIX_CHARS: usize = 8;

static HANDOFF_HEAD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?im)^[ \t]*(?:#{1,6}[ \t]*|\*\*)?Handoff(?-u:\b)[^\n]*").expect("fixed pattern"));
static AGENT_ID_TOKEN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)(?-u:\b)[0-9a-f]{8,}(?-u:\b)").expect("fixed pattern"));
static LABELS: LazyLock<[Regex; 4]> = LazyLock::new(|| {
    HANDOFF_LABELS.map(|label| Regex::new(&format!(r"(?i)(?:^|[{JS_SPACE}*.;]){label}\**[ \t]*:")).expect("fixed pattern"))
});

/// The path the row names under `key`, when agent output may be read there; "" otherwise.
fn row_path(row: &Row, key: &str, env: &Env) -> String {
    let named = string_or_empty(row.get(key));
    checked_output(&named, &claude_home(env)).unwrap_or("").to_string()
}

fn transcript_key(row: &Row) -> &'static str {
    if string_or_empty(row.get("transcript")).is_empty() { "outputFile" } else { "transcript" }
}

fn transcript_of(row: &Row, env: &Env) -> String {
    row_path(row, transcript_key(row), env)
}

/// The context size the roster row or its live output names.
pub fn context_tokens(row: &Row, env: &Env) -> Option<f64> {
    if let Some(tokens) = row.get("tokens").and_then(Value::as_f64) {
        return Some(tokens);
    }
    let output = row_path(row, "outputFile", env);
    let live = row.get("status").and_then(Value::as_str) == Some("in-flight") && !output.is_empty();
    if live {
        last_context_tokens(&output)
    } else {
        None
    }
}

pub fn waste_report(row: &Row, env: &Env, collapse: Collapse) -> Option<Breakdown> {
    waste_of(&transcript_of(row, env), env, collapse)
}

fn flagged(waste: &Breakdown) -> bool {
    waste.garbage > WASTE_RETIRE_SHARE && waste.avoidable_tokens >= WASTE_MIN_TOKENS
}

/// The rows whose waste share is flagged, each with its measurement.
pub fn over_waste<'a>(rows: &'a [Row], env: &Env, collapse: Collapse) -> Vec<(&'a Row, Breakdown)> {
    // Judging a path resolves its links on disk, the dearest step of a row, and a roster has many: resolved side by side.
    let named: Vec<String> = rows.iter().map(|row| string_or_empty(row.get(transcript_key(row)))).collect();
    let paths = spread(&named, |name| checked_output(name, &claude_home(env)).unwrap_or("").to_string());
    rows.iter().zip(paths).filter_map(|(row, path)| waste_of(&path, env, collapse).filter(flagged).map(|waste| (row, waste))).collect()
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
    let Some(waste) = waste_report(row, env, collapse).filter(flagged) else {
        return String::new();
    };
    let named: Vec<String> = waste.avoidable.iter().take(NAMED_LINES).map(|r| format!("{} {}", r.label, thousands(r.tokens as f64))).collect();
    let id = id_of(row);
    let made = breakdown_line(&transcript_of(row, env), context_tokens(row, env), &id, env, collapse);
    let composition = if made.is_empty() { String::new() } else { format!(" Composition: {made}") };
    format!(
        " !! WASTE {}% of context ({}) is avoidable (KIT-D149): the session coordinator retires or redirects this agent. Avoidable: {}. Fix: {}. Request the handoff first: SendMessage {id} \"{}\"{composition}",
        jstext::number_text((waste.garbage * PERCENT + 0.5).floor()),
        thousands(waste.avoidable_tokens as f64),
        named.join("; "),
        waste.hints.join("; "),
        handoff_request(row),
    )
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

/// What the handoff check reads besides the roster rows.
#[derive(Clone, Copy)]
pub struct HandoffSources<'a> {
    pub table: &'a [Project],
    pub definitions: &'a Definitions<'a>,
    pub collapse: Collapse<'a>,
    pub notes: TicketNotes<'a>,
}

/// Flagged writer rows owning a todo or doing ticket whose handoff is not in the ticket Notes yet.
pub fn missing_handoffs<'a>(root: &str, rows: &'a [Row], tickets: &[String], sources: &HandoffSources) -> Vec<&'a Row> {
    let HandoffSources { table, definitions, collapse, notes } = *sources;
    let still_open = |ticket: &String| {
        let status = ticket_meta(definitions.env, root, ticket, table).map(|m| m.status).unwrap_or_default();
        matches!(status.as_str(), "todo" | "doing" | "")
    };
    let missing = |row: &Row| {
        let owned: Vec<String> = owned_tickets(root, row, tickets, table, notes).into_iter().filter(still_open).collect();
        let written = |ticket: &String| {
            let text = ticket_store(root, ticket, table, notes).and_then(|store| notes(&store, ticket)).unwrap_or_default();
            has_handoff(&text, &id_of(row))
        };
        !owned.is_empty() && !owned.iter().any(written) && !read_only_row(definitions, root, &Value::Object(row.clone()))
    };
    // Waste is measured last: it opens a transcript, and only a row owing a handoff can be refused over it.
    let flagged_row = |row: &&Row| waste_report(row, definitions.env, collapse).is_some_and(|waste| flagged(&waste));
    rows.iter().filter(|row| missing(row)).filter(flagged_row).collect()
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
