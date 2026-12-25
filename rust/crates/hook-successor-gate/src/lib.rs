//! Stop (hooks/successor-gate.mjs): the work ended workers left open, listed once per distinct set. It never blocks.

use hook_core::{Answer, Call, Check, Verdict};
use hook_dispatch_rules::live_roster::live_roster_rows;
use hook_reply_rules::stop::{field, session, set};
use hook_session_rules::handback::{reconcile_handbacks, Options};
use hook_session_rules::Host;
use kit_broker::slots::collapse_repeats::{collapse_repeats, MIN_RUN};
use kit_store::exclusions::exclude_footer;
use kit_store::frameworks::block_once::first_sighting;
use kit_store::questions::bill_of_work::open_notice;
use kit_store::tickets::agent_roster::{partition_agents, read_agents, AGENT_ROSTER_TAIL};

pub const CHECK: &dyn Check = &SuccessorGate;

const CHECK_ID: &str = "successor";

pub struct SuccessorGate;

impl Check for SuccessorGate {
    fn name(&self) -> &'static str {
        "successor-gate"
    }

    fn check_id(&self) -> &'static str {
        CHECK_ID
    }

    fn run(&self, call: &Call) -> Verdict {
        if set(call, "stop_hook_active") || !call.adopted() {
            return Ok(Answer::pass());
        }
        let root = call.root();
        let mut rows = read_agents(&root, AGENT_ROSTER_TAIL, None);
        if !partition_agents(rows.clone(), call.clock.now_ms).in_flight.is_empty() {
            // Asking for the live rows writes the verdict on each agent that died without a stop.
            live_roster_rows(&root, call.clock, &call.env, &call.kit_root);
            rows = read_agents(&root, AGENT_ROSTER_TAIL, None);
        }
        let session_id = field(call, "session_id");
        let collapse = |lines: &[&str]| collapse_repeats(lines, MIN_RUN);
        let options = Options {
            host: Host { env: &call.env, kit_root: &call.kit_root },
            now_ms: call.clock.now_ms,
            session_id,
            auto_ack: true,
            collapse: &collapse,
            ladder: None,
        };
        let mut items = reconcile_handbacks(&root, &rows, &options)?;
        items.retain(|item| !call.excluded(CHECK_ID, item.ticket.as_deref().or(item.job.as_deref()).unwrap_or("")));
        if items.is_empty() {
            return Ok(Answer::pass());
        }
        let finding = items.iter().map(|i| format!("{}:{}", i.key, i.step)).collect::<Vec<_>>().join(",");
        if !first_sighting(&format!("successor-{}", session(call)), &finding, &call.env) {
            return Ok(Answer::pass());
        }
        let facts: Vec<String> = items.iter().map(|i| format!("  {}", i.text)).collect();
        let notice = open_notice(&facts, &format!("{} ended worker(s) left work open (KIT-D132).", items.len()));
        Ok(Answer::pass().note(&format!("\n{notice}\n{}", exclude_footer(CHECK_ID, &call.transcript()))))
    }
}
