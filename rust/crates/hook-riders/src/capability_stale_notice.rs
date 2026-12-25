//! UserPromptSubmit: tells the maintainer and the session, once per session and state, that the capability table is near or
//! past its refresh limit, before dispatches stop (hooks/capability-stale-notice.mjs).

use hook_core::{Answer, Call, Check, Verdict};
use hook_dispatch_rules::capability_stale::{stale_notice, stale_state, STALE_TABLE_CHECK};
use hook_dispatch_rules::model_lineup::capability_status;
use hook_reply_rules::stop::session;
use serde_json::json;

use crate::news;

pub struct CapabilityStaleNotice;

impl Check for CapabilityStaleNotice {
    fn name(&self) -> &'static str {
        "capability-stale-notice"
    }

    fn check_id(&self) -> &'static str {
        STALE_TABLE_CHECK
    }

    fn run(&self, call: &Call) -> Verdict {
        let root = call.root();
        if !call.agent().is_empty() || !call.adopted() || call.excluded(STALE_TABLE_CHECK, &root) {
            return Ok(Answer::pass());
        }
        let status = capability_status(&call.env, &call.kit_root, call.clock.now_ms)?;
        let Some(state) = stale_state(&status) else { return Ok(Answer::pass()) };
        let told = json!({ "session": session(call), "state": state, "asOf": status.as_of });
        if !news(call, &root, "capability-stale-told", &told) {
            return Ok(Answer::pass());
        }
        let (for_chris, for_session) = stale_notice(state, &status, call.clock, &call.env, &call.kit_root);
        Ok(Answer::pass().tell_user(for_chris).context(for_session))
    }
}
