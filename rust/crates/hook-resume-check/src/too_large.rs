//! An agent that has grown large gets no new job: every step of it re-sends all of its context (KIT-D254). A message
//! that stops it, corrects the work in hand or answers its question passes, and so does anything said to an agent still
//! at that work.

use hook_core::Call;
use hook_session_rules::successor::dispatched_tickets;
use kit_store::agent_size::{context_size, last_step, tokens};
use kit_store::dispatch::dispatch_context::tickets_cited;
use kit_store::subagent_transcript::is_id;
use kit_store::tickets::agent_roster::Row;

use crate::open_batch::{agent_file, has_ended};

/// The marks a message starts with to say it is no new job. A brief's `[stop: <condition>]` is none of them.
const PASSES: [&str; 4] = ["[stop]", "[correction]", "[answer]", "[write-handoff]"];
const JOB_MARK: &str = "[job:";
const HANDBACK: &str = "SubagentHandback";

/// Whether the agent's last step ends its work: a hand-back, or a reply that ends its turn.
fn handed_back(path: &str) -> bool {
    last_step(path).is_some_and(|row| {
        let message = &row["message"];
        let calls = message["content"].as_array().is_some_and(|blocks| blocks.iter().any(|block| block["type"] == "tool_use" && block["name"] == HANDBACK));
        calls || matches!(message["stop_reason"].as_str(), Some("end_turn" | "stop_sequence"))
    })
}

/// A job the agent was not dispatched for: a brief's job tag, or a ticket not its own.
fn names_new_work(message: &str, row: Option<&Row>) -> bool {
    let own = row.map(dispatched_tickets).unwrap_or_default();
    message.contains(JOB_MARK) || tickets_cited(message).iter().any(|ticket| !own.contains(ticket))
}

/// Why `message` to `agent` is not sent, when the agent is at or over `limit` tokens and the message gives it a new job.
pub(crate) fn refusal(call: &Call, agent: &str, message: &str, row: Option<&Row>, limit: u64) -> Option<String> {
    let said = message.trim_start().to_lowercase();
    if !is_id(agent) || PASSES.iter().any(|mark| said.starts_with(mark)) {
        return None;
    }
    let file = agent_file(call, agent)?;
    let size = context_size(&file).filter(|&size| size >= limit)?;
    if !names_new_work(message, row) && !handed_back(&file) && !has_ended(call, agent) {
        return None;
    }
    Some(format!(
        "NOT SENT: {agent} is at {} tokens of context, and from {} it gets no new job (KIT-D254): every step of it re-sends all \
         of that. Send a fresh agent, briefed from the ticket and the Handoff block in the ticket Notes; where there is no \
         Handoff yet, a message marked [write-handoff] asks {agent} for one. To stop it, correct the work in hand or answer its \
         question, start the message with [stop], [correction] or [answer].",
        tokens(size),
        tokens(limit)
    ))
}
