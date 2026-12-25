//! UserPromptSubmit: the closing-reply shape, before the reply is written (hooks/reply-shape-notice.mjs). Silent where the
//! closing-reply gate would not judge.

use hook_core::{Answer, Call, Check, Verdict};
use hook_reply_rules::closing_reply::{expand_asked, shape_hint};
use hook_reply_rules::stop::field;
use hook_reply_rules::stop_rules_config::closing_limits;
use kit_store::dispatch::turn_text::is_system_notice;

const CHECK_ID: &str = "closing-reply";

pub struct ReplyShapeNotice;

impl Check for ReplyShapeNotice {
    fn name(&self) -> &'static str {
        "reply-shape-notice"
    }

    fn check_id(&self) -> &'static str {
        CHECK_ID
    }

    fn run(&self, call: &Call) -> Verdict {
        let prompt = field(call, "prompt");
        let silent = !call.agent().is_empty() || !call.adopted() || call.excluded(CHECK_ID, ".");
        if silent || (!is_system_notice(prompt) && expand_asked(prompt)) {
            return Ok(Answer::pass());
        }
        Ok(Answer::pass().context(shape_hint(&closing_limits(&call.root()))))
    }
}
