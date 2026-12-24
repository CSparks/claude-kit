//! Dispatch-guard checks for agent waste (hooks/dispatch-context.mjs); no check looks at context size.

use std::sync::LazyLock;

use kit_base::Env;
use regex::Regex;
use serde_json::Value;

use super::agent_context::{handoff_request, missing_handoffs, over_waste, waste_flag, HandoffSources};
use super::context_breakdown::Collapse;
use super::{js_string, string_or_empty, Row};
use crate::tickets::gate_tokens::HANDOFF_WAIVED;

pub const WASTE_CHECK: &str = "agent-waste";
pub const HANDOFF_CHECK: &str = "handoff-before-replace";

static TICKET_ID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?-u:\b)[A-Z][A-Z0-9]+-T[0-9]{1,4}(?-u:\b)").expect("fixed pattern"));

/// The ticket ids a brief names, each once, in order.
pub fn tickets_cited(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for found in TICKET_ID.find_iter(text) {
        if !out.iter().any(|t| t == found.as_str()) {
            out.push(found.as_str().to_string());
        }
    }
    out
}

fn id_and_scope(row: &Row) -> String {
    let id = row.get("id").map(js_string).unwrap_or_else(|| "undefined".to_string());
    let scope = string_or_empty(row.get("scope"));
    format!("  {id} ({})", if scope.is_empty() { "?" } else { &scope })
}

/// Warns of roster agents whose context is mostly avoidable output.
pub fn waste_warning(rows: &[Row], env: &Env, collapse: Collapse) -> Option<String> {
    let over = over_waste(rows, env, collapse);
    if over.is_empty() {
        return None;
    }
    let mut lines = vec!["WARNING: agents whose context is mostly avoidable output (KIT-D149): the session coordinator retires or redirects them.".to_string()];
    lines.extend(over.iter().map(|(row, _)| format!("{}{}", id_and_scope(row), waste_flag(row, env, collapse))));
    Some(lines.join("\n"))
}

/// What `handoff_block` reads besides the brief.
pub struct HandoffQuery<'a> {
    pub root: &'a str,
    pub prompt: &'a str,
    pub footer: &'a str,
    pub rows: &'a [Row],
    pub sources: HandoffSources<'a>,
}

/// Refuses a dispatch citing a ticket whose wasteful agent has not left its handoff block.
pub fn handoff_block(query: &HandoffQuery) -> Option<String> {
    if HANDOFF_WAIVED.is_in(query.prompt) {
        return None;
    }
    let cited = tickets_cited(query.prompt);
    if cited.is_empty() {
        return None;
    }
    let missing = missing_handoffs(query.root, query.rows, &cited, &query.sources);
    let first = missing.first()?;
    let mut lines = vec!["BLOCKED: this dispatch replaces an agent flagged for waste that has not written its handoff (KIT-D149).".to_string()];
    lines.extend(missing.iter().map(|row| {
        let id = row.get("id").map(js_string).unwrap_or_else(|| "undefined".to_string());
        let tickets: Vec<String> = row.get("tickets").and_then(Value::as_array).into_iter().flatten().map(js_string).collect();
        format!("{} on {}: no \"Handoff {id}\" block with Jobs:, State:, Next:, Files: in the ticket Notes.", id_and_scope(row), tickets.join(", "))
    }));
    lines.extend([
        String::new(),
        format!("Ask for it first: SendMessage the agent with: {}", handoff_request(first)),
        "Then dispatch the fresh agent, briefed from the ticket and that handoff. A handoff in a session scratchpad does not count: it dies with the session.".to_string(),
        "Only if the handoff is impossible: include [handoff-waived: <reason>] in the prompt.".to_string(),
        String::new(),
        query.footer.to_string(),
    ]);
    Some(lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cited_tickets_are_listed_once() {
        assert_eq!(tickets_cited("KIT-T1 and RDG-T22, KIT-T1; not kit-T3 or KIT-T12345"), ["KIT-T1", "RDG-T22"]);
    }
}
