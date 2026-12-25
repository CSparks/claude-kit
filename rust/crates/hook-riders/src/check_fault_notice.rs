//! UserPromptSubmit: tells the agent about a check that failed where no channel reached it, at a stop or a compaction
//! (hooks/check-fault-notice.mjs).

use hook_core::{Answer, Call, Check, Verdict};
use hook_reply_rules::stop::field;
use kit_store::tickets::check_fault::take_pending_faults;

pub struct CheckFaultNotice;

impl Check for CheckFaultNotice {
    fn name(&self) -> &'static str {
        "check-fault-notice"
    }

    fn check_id(&self) -> &'static str {
        "pending-notice"
    }

    fn run(&self, call: &Call) -> Verdict {
        let held = take_pending_faults(&call.env, field(call, "session_id"));
        Ok(if held.is_empty() { Answer::pass() } else { Answer::pass().context(held.join("\n")) })
    }
}
