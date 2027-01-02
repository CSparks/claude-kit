//! PreToolUse on SendMessage (hooks/resume-check.mjs): a message to an existing agent resumes it. Its roster row gets a
//! status-less `resumed` row that carries the model forward, its finished broker jobs are acknowledged, and the tickets
//! the message names (else those it was dispatched for) are recorded as taken over. It matters to SendMessage only.
//!
//! Its two warnings, an unlabelled row and a wasteful context, go to standard error of a call that is let through: they
//! reach no agent.

mod kept;
mod open_batch;
mod too_large;

use hook_core::{Answer, Call, Check, Verdict};
use kit_store::exclusions::exclude_footer;
use hook_session_rules::handback::broker_dir;
use hook_session_rules::reopened::record_reopen;
use hook_session_rules::successor::dispatched_tickets;
use kit_base::jstext;
use kit_broker::slots::collapse_repeats::{collapse_repeats, MIN_RUN};
use kit_broker::slots::finished_ack::ack_agent;
use kit_store::cache::{project_items, Query, Unavailable};
use kit_store::dispatch::agent_context::{handoff_count, waste_flag};
use kit_store::dispatch::dispatch_context::{tickets_cited, WASTE_CHECK};
use kit_store::dispatch::gate_jobs::read_ladder;
use kit_store::questions::agent_format::row_model_display;
use kit_store::tickets::agent_roster::{read_agents, record_agent, Row, AGENT_ROSTER_TAIL};
use kit_store::tickets::model_tag::Definitions;
use serde_json::Value;

pub use kept::KEPT;

pub const CHECK: &dyn Check = &ResumeCheck;

pub struct ResumeCheck;

const CHECK_ID: &str = "resume";

impl Check for ResumeCheck {
    fn name(&self) -> &'static str {
        "resume-check"
    }

    fn check_id(&self) -> &'static str {
        CHECK_ID
    }

    fn run(&self, call: &Call) -> Verdict {
        if !call.adopted() {
            return Ok(Answer::pass());
        }
        let input = call.payload.tool_input();
        let target = ["to", "agent_id", "agentId"].iter().filter_map(|key| input.get(*key)?.as_str()).map(jstext::trim).find(|to| !to.is_empty());
        let Some(target) = target else {
            return Ok(Answer::pass());
        };
        let root = call.root();
        let message = ["message", "prompt"].iter().find_map(|key| input.get(*key).filter(|v| !v.is_null())).and_then(Value::as_str).unwrap_or("");
        let row = read_agents(&root, AGENT_ROSTER_TAIL, None).into_iter().find(|r| r.get("id").and_then(Value::as_str) == Some(target));
        let ladder = read_ladder(&Definitions { env: &call.env, kit_root: &call.kit_root }).ok();
        // Ahead of the roster writes: a message held back resumes nobody. Ahead of the keeping too: a refused job is not kept.
        let held = if call.excluded(CHECK_ID, &root) {
            None
        } else {
            let limit = ladder.as_ref().and_then(|ladder| ladder.agent_size.no_new_work);
            limit.and_then(|limit| too_large::refusal(call, target, message, row.as_ref(), limit)).or_else(|| open_batch::held_back(call, target, message))
        };
        if let Some(why) = held {
            return Ok(Answer::refuse(format!("{why}\n{}", exclude_footer(CHECK_ID, &call.transcript()))));
        }
        let mut answer = Answer::pass();
        let text = |row: &Row, key: &str| row.get(key).and_then(Value::as_str).filter(|v| !v.is_empty()).map(str::to_string);
        let scope = |row: &Row| text(row, "scope").unwrap_or_else(|| "?".to_string());
        if let Some(row) = &row {
            let id = text(row, "id").unwrap_or_default();
            if row_model_display(row, ladder.as_ref()).is_empty() {
                answer = answer.note(&format!("!! resuming {id} ({}): its roster row carries no model, so its panel row shows none (KIT-T461). Re-dispatch it with an explicit model if it keeps running.\n", scope(row)));
            }
            if let Some(model) = text(row, "model").or_else(|| text(row, "resolvedModel")) {
                let resumed: Row = [("id", Value::from(id.clone())), ("model", model.into()), ("resumed", true.into()), ("source", "sendmessage".into())]
                    .into_iter()
                    .map(|(key, value)| (key.to_string(), value))
                    .collect();
                record_agent(&root, &resumed, call.clock.now_ms, ladder.as_ref(), &call.env);
            }
            if !call.excluded(WASTE_CHECK, &root) {
                let flag = waste_flag(row, &call.env, &|lines: &[&str]| collapse_repeats(lines, MIN_RUN));
                if !flag.is_empty() {
                    answer = answer.warn(&format!("!! resuming {id} ({}):{flag}\n", scope(row)));
                }
            }
        }
        ack_agent(&broker_dir(&root), target, "", call.clock.now_ms)?;
        let named =tickets_cited(message);
        let tickets = match &row {
            Some(row) if named.is_empty() => dispatched_tickets(row),
            _ => named,
        };
        let agent = row.as_ref().and_then(|row| text(row, "id")).unwrap_or_else(|| target.to_string());
        if !tickets.is_empty() {
            let handoffs = match handoffs(call, &root, &tickets, &agent) {
                Ok(counts) => counts,
                Err(why) => {
                    answer = answer.warn(&format!("{why}\n"));
                    Vec::new()
                }
            };
            record_reopen(&root, &agent, &tickets, &handoffs, &call.iso_now());
        }
        Ok(answer)
    }
}

/// The handoffs each ticket's file already holds from the agent; 0 for a ticket the database does not name.
fn handoffs(call: &Call, root: &str, tickets: &[String], agent: &str) -> Result<Vec<(String, usize)>, Unavailable> {
    let ids: Vec<&str> = tickets.iter().map(String::as_str).collect();
    let items = project_items(&call.env, root, Query { stores: &["tickets"], ids: &ids, ..Query::default() })?;
    let count = |ticket: &String| {
        let file = items.iter().find(|(item, _)| item.id == *ticket).and_then(|(_, path)| std::fs::read(path).ok());
        file.map_or(0, |bytes| handoff_count(&String::from_utf8_lossy(&bytes), agent))
    };
    Ok(tickets.iter().map(|ticket| (ticket.clone(), count(ticket))).collect())
}
