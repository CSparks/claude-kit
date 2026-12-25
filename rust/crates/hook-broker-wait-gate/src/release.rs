//! PostToolUseFailure (Bash|PowerShell): forgets what the gate counted for a call that never ran
//! (hooks/broker-wait-release.mjs). Never refuses.

use hook_core::{Answer, Call, Check, Verdict};
use kit_base::jstext;
use kit_broker::broker_calls::broker_calls;
use kit_broker::slots::broker_wait_state::{digest, has_job_id, job_id, never_started, wait_slot};
use serde_json::Value;

use crate::{list_of, words_of};

pub const RELEASE: &dyn Check = &BrokerWaitRelease;

pub struct BrokerWaitRelease;

fn forget_one(state: &mut Value, key: &str, value: &str) {
    let mut list = list_of(state, key);
    if let Some(at) = list.iter().rposition(|held| held == value) {
        list.remove(at);
    }
    state[key] = list.into();
}

impl Check for BrokerWaitRelease {
    fn name(&self) -> &'static str {
        "broker-wait-release"
    }

    fn check_id(&self) -> &'static str {
        "release"
    }

    fn run(&self, call: &Call) -> Verdict {
        let agent = call.agent();
        let command = jstext::trim(call.payload.command());
        if agent.is_empty() || command.is_empty() {
            return Ok(Answer::pass());
        }
        let calls = broker_calls(command);
        if calls.is_empty() || !call.adopted() {
            return Ok(Answer::pass());
        }
        let output = match call.payload.get("error").filter(|v| !v.is_null()) {
            Some(error) => error.as_str().unwrap_or(""),
            None => call.payload.tool_response().and_then(Value::as_str).unwrap_or(""),
        };
        let unstarted = never_started(output);
        let unqueued = unstarted || !has_job_id(output);
        let (turns, root, slot) = (tree_changes::turns_of(call), call.root(), wait_slot(&agent));
        let Some(mut state) = turns.read(&root, &slot).filter(Value::is_object) else { return Ok(Answer::pass()) };
        for broker in &calls {
            if broker.script == "wait" && unstarted {
                forget_one(&mut state, "waited", job_id(&words_of(broker)));
            }
            if broker.script == "submit" && unqueued {
                forget_one(&mut state, "submits", &digest(command));
            }
        }
        turns.write(&root, &state, &slot);
        Ok(Answer::pass())
    }
}
