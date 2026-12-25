//! Stop, a rider of flush (hooks/closing-reply-gate.mjs): the closing reply answers what was last asked, in plain
//! words. A sectioned reply, or one whose first line is no answer, is refused once per reply; one over the size limits
//! is only nudged.

use hook_core::{Answer, Call, Check, Verdict};
use hook_reply_rules::closing_reply::{closing_problems, concision_nudge, expand_asked, length_overages, shortening};
use hook_reply_rules::latest_message::latest_of;
use hook_reply_rules::stop::{closing_text, digest, reached, session, set};
use hook_reply_rules::stop_rules_config::{closing_limits, ClosingLimits, NO_LIMIT};
use kit_base::jstext;
use kit_store::exclusions::exclude_footer;
use kit_store::frameworks::block_once::first_sighting;

pub const CHECK: &dyn Check = &ClosingReplyGate;

const CHECK_ID: &str = "closing-reply";
const QUESTION_TOOLS: [&str; 2] = ["AskUserQuestion", "request_user_input"];

pub struct ClosingReplyGate;

impl Check for ClosingReplyGate {
    fn name(&self) -> &'static str {
        "closing-reply-gate"
    }

    fn check_id(&self) -> &'static str {
        CHECK_ID
    }

    fn run(&self, call: &Call) -> Verdict {
        if set(call, "stop_hook_active") || !call.agent().is_empty() || !call.adopted() || call.excluded(CHECK_ID, ".") {
            return Ok(Answer::pass());
        }
        let reply = closing_text(call);
        let latest = digest(call).and_then(|digest| latest_of(&digest));
        if jstext::trim(&reply).is_empty() || latest.as_ref().is_some_and(|l| expand_asked(&l.text)) {
            return Ok(Answer::pass());
        }
        let root = call.root();
        let mut limits: ClosingLimits = closing_limits(&root);
        // After a questionnaire reached him the whole summary may be restated.
        if reached(call, &QUESTION_TOOLS) {
            limits.words = NO_LIMIT;
            limits.lines = NO_LIMIT;
        }
        let question = latest.filter(|l| !l.answered).map(|l| l.text).unwrap_or_default();
        let problems = closing_problems(&reply, &question);
        let overages = length_overages(&reply, &limits);
        let session = session(call);
        if problems.is_empty() {
            if !overages.is_empty() && first_sighting(&format!("closing-nudge-{session}"), &reply, &call.env) {
                return Ok(Answer::pass().note(&format!("\n{}\n", concision_nudge(&overages, &limits).join("\n"))));
            }
            return Ok(Answer::pass());
        }
        if !first_sighting(&format!("closing-reply-{session}"), &reply, &call.env) {
            return Ok(Answer::pass());
        }
        let mut lines = vec![
            String::new(),
            format!("Closing reply off the question or sectioned (KIT-T1888, RDG-D275): {}.", problems.join("; ")),
            "The closing reply is the one message he reads: it answers what he asked, first, in plain words.".to_string(),
        ];
        lines.extend(shortening(&question));
        if !overages.is_empty() {
            lines.extend(concision_nudge(&overages, &limits));
        }
        lines.extend([String::new(), exclude_footer(CHECK_ID, &call.transcript())]);
        Ok(Answer::refuse(lines.join("\n")))
    }
}
