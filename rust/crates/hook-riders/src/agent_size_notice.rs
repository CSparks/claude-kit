//! PostToolUse of a subagent: once its context reaches the wind-down size it is told, once, to finish and end; nothing is
//! cut off and no tool blocked. PostToolUse and UserPromptSubmit of the main session: the lines about finished agents whose
//! runs were wasteful are handed over (KIT-D254).

use std::sync::{Mutex, PoisonError};

use hook_core::{Answer, Call, Check, Event, Verdict};
use kit_store::agent_size::{context_size, take_notices, tokens};
use kit_store::dispatch::gate_jobs::read_ladder;
use kit_store::subagent_transcript::is_id;
use kit_store::tickets::model_tag::Definitions;
use kit_store::turn_state::TurnStore;
use serde_json::Value;

const CHECK_ID: &str = "agent-size";
/// The answers of one round come side by side, and one of them carries the order.
static TURN: Mutex<()> = Mutex::new(());

pub struct AgentSizeNotice;

fn wind_down(call: &Call, agent: &str) -> Option<String> {
    let session = call.payload.session_id();
    if session.is_empty() || !is_id(agent) {
        return None;
    }
    let (store, slot) = (TurnStore::of(&call.env), format!("wound-down-{agent}"));
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    if store.read(session, &slot).is_some() {
        return None;
    }
    let limit = read_ladder(&Definitions { env: &call.env, kit_root: &call.kit_root }).ok()?.agent_size.wind_down?;
    let size = context_size(&call.transcript()).filter(|&size| size >= limit)?;
    // An answer given past its time reaches nobody, so the order waits for the next call.
    if call.time_is_up() {
        return None;
    }
    store.write(session, &Value::from(size), &slot);
    Some(format!(
        "AGENT SIZE (KIT-D254): your context is {} tokens, past {}, and every further step re-sends all of it. Finish the step \
         in hand, leave every crate you edited compiling, write your Handoff (labelled Jobs:, State:, Next:, Files:) in the \
         ticket Notes or your report, and end. Discard nothing; no tool is blocked.",
        tokens(size),
        tokens(limit)
    ))
}

impl Check for AgentSizeNotice {
    fn name(&self) -> &'static str {
        "agent-size-notice"
    }

    fn check_id(&self) -> &'static str {
        CHECK_ID
    }

    fn run(&self, call: &Call) -> Verdict {
        if !call.adopted() {
            return Ok(Answer::pass());
        }
        let agent = call.agent();
        let said = if !agent.is_empty() {
            let after_tool = call.event() == Event::PostToolUse;
            after_tool.then(|| wind_down(call, &agent)).flatten()
        } else if call.time_is_up() {
            None
        } else {
            let lines = take_notices(&call.env, call.payload.session_id());
            (!lines.is_empty()).then(|| lines.join("\n"))
        };
        Ok(said.map_or_else(Answer::pass, |said| Answer::pass().context(said)))
    }
}
