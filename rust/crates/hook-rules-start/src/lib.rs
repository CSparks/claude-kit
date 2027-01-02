//! SessionStart: every start prints the rules of the main session whole, as a message of its own, in any folder. When the
//! register cannot be read the message says so in place of the rules. Never a refusal. A start that left nothing of the
//! conversation forgets which rules were shown, so they are shown again with their work.

use hook_core::{Answer, Call, Check, Verdict};
use hook_session_rules::rule_block::rules_message;
use kit_store::rules::shown::forget;

pub const CHECK: &dyn Check = &RulesStart;

const NOT_PRINTED: &str = "!! STANDING RULES NOT PRINTED (KIT-D201): the rule register could not be read";
/// The starts after which what was shown is no longer in the context.
const EMPTIED: [&str; 2] = ["compact", "clear"];

pub struct RulesStart;

impl Check for RulesStart {
    fn name(&self) -> &'static str {
        "rules-start"
    }

    fn check_id(&self) -> &'static str {
        "rules-start"
    }

    fn run(&self, call: &Call) -> Verdict {
        if EMPTIED.contains(&call.payload.text("source")) {
            forget(&call.env, call.payload.session_id());
        }
        let message = rules_message(&call.kit_root)
            .unwrap_or_else(|error| format!("{NOT_PRINTED} ({error}). Read docs/rules/register.tsv in the claude-kit runtime and tell the maintainer."));
        Ok(Answer::pass().print(&format!("{message}\n")))
    }
}
