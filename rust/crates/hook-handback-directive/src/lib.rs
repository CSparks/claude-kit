//! UserPromptSubmit (hooks/handback-directive.mjs): the work ended workers left open is put in the model's context once
//! per distinct set and session, as a notice to relay. It orders no dispatch, reopen or resume.

use hook_core::{Answer, Call, Check, Verdict};
use hook_dispatch_rules::live_roster::read_reconciled;
use hook_reply_rules::stop::{field, session, turn_store};
use hook_session_rules::handback::{reconcile_handbacks, Options};
use hook_session_rules::Host;
use kit_base::Env;
use kit_broker::slots::collapse_repeats::{collapse_repeats, MIN_RUN};
use kit_store::frameworks::block_once::first_sighting;
use kit_store::questions::bill_of_work::open_notice;
use kit_store::tickets::agent_roster::{partition_agents, read_agents, AGENT_ROSTER_TAIL};
use kit_store::unchecked_handbacks;

pub const CHECK: &dyn Check = &HandbackDirective;

const CHECK_ID: &str = "successor";

pub struct HandbackDirective;

/// Does the searching the check does at this session's prompt and drops what it found: the answers stay in this process's
/// caches, each held only while its transcript keeps its time and size. Acknowledges nothing and says nothing.
pub fn read_ahead(root: &str, session: &str, env: &Env, kit_root: &str, now_ms: i64) {
    let rows = read_agents(root, AGENT_ROSTER_TAIL, None);
    let collapse = |lines: &[&str]| collapse_repeats(lines, MIN_RUN);
    let options = Options { host: Host { env, kit_root }, now_ms, session_id: session, auto_ack: false, collapse: &collapse, ladder: None };
    // A failure here is met and reported by the prompt's own reading.
    let _ = reconcile_handbacks(root, &rows, &options);
}

impl Check for HandbackDirective {
    fn name(&self) -> &'static str {
        "handback-directive"
    }

    fn check_id(&self) -> &'static str {
        CHECK_ID
    }

    fn run(&self, call: &Call) -> Verdict {
        if !call.adopted() {
            return Ok(Answer::pass());
        }
        let root = call.root();
        let rows = call.env.timed("roster", || {
            let rows = read_agents(&root, AGENT_ROSTER_TAIL, None);
            // Reconciling writes a verdict on each agent that died without a stop; only the written row has its end time.
            let in_flight = !partition_agents(rows.clone(), call.clock.now_ms).in_flight.is_empty();
            if in_flight && read_reconciled(&root, call.clock, &call.env, &call.kit_root) != rows {
                read_agents(&root, AGENT_ROSTER_TAIL, None)
            } else {
                rows
            }
        });
        let collapse = |lines: &[&str]| collapse_repeats(lines, MIN_RUN);
        let options = Options {
            host: Host { env: &call.env, kit_root: &call.kit_root },
            now_ms: call.clock.now_ms,
            session_id: field(call, "session_id"),
            auto_ack: true,
            collapse: &collapse,
            ladder: None,
        };
        let mut items = call.env.timed("handbacks", || reconcile_handbacks(&root, &rows, &options))?;
        items.retain(|item| !call.excluded(CHECK_ID, item.ticket.as_deref().or(item.job.as_deref()).unwrap_or("")));
        let unchecked: String = unchecked_handbacks::tell(&turn_store(call), &root, field(call, "session_id")).iter().map(|line| format!("{line}\n")).collect();
        if items.is_empty() {
            return Ok(Answer::pass().print(&unchecked));
        }
        let finding = items.iter().map(|i| format!("{}:{}", i.key, i.step)).collect::<Vec<_>>().join(",");
        if !call.env.timed("say", || first_sighting(&format!("handback-prompt-{}", session(call)), &finding, &call.env)) {
            return Ok(Answer::pass().print(&unchecked));
        }
        let facts: Vec<String> = items.iter().map(|i| format!("  {}", i.text)).collect();
        let notice = open_notice(&facts, &format!("{} ended worker(s) left work open (KIT-D132).", items.len()));
        Ok(Answer::pass().print(&format!("{unchecked}{notice}\n")))
    }
}
