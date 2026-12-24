//! Dispatch-guard checks for agent waste (hooks/dispatch-context.mjs); no check looks at context size.

use std::sync::LazyLock;

use kit_base::Env;
use regex::Regex;

use super::context_breakdown::Collapse;
use super::ticket_store::{Project, TicketNotes};
use super::Row;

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

/// Warns of roster agents whose context is mostly avoidable output.
pub fn waste_warning(rows: &[Row], env: &Env, collapse: Collapse) -> Option<String> {
    todo!()
}

/// What `handoff_block` reads besides the brief.
pub struct HandoffQuery<'a> {
    pub root: &'a str,
    pub prompt: &'a str,
    pub footer: &'a str,
    pub rows: &'a [Row],
    pub table: &'a [Project],
    pub env: &'a Env,
    pub collapse: Collapse<'a>,
    pub notes: TicketNotes<'a>,
}

/// Refuses a dispatch citing a ticket whose wasteful agent has not left its handoff block.
pub fn handoff_block(query: &HandoffQuery) -> Option<String> {
    todo!()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cited_tickets_are_listed_once() {
        assert_eq!(tickets_cited("KIT-T1 and RDG-T22, KIT-T1; not kit-T3 or KIT-T12345"), ["KIT-T1", "RDG-T22"]);
    }
}
