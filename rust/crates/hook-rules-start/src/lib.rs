//! SessionStart (hooks/rules-start.mjs): every start prints the standing-rules block whole, as a message of its own,
//! in any folder. When the block cannot be read the message says so in place of the rules. Never a refusal.

use hook_core::{Answer, Call, Check, Verdict};
use hook_session_rules::rule_block::read_rule_block;

pub const CHECK: &dyn Check = &RulesStart;

const NOT_PRINTED: &str = "!! STANDING RULES NOT PRINTED (KIT-D201): the rules block could not be loaded";

pub struct RulesStart;

impl Check for RulesStart {
    fn name(&self) -> &'static str {
        "rules-start"
    }

    fn check_id(&self) -> &'static str {
        "rules-start"
    }

    fn run(&self, call: &Call) -> Verdict {
        let message = match read_rule_block(&call.kit_root) {
            Ok(block) => block.text(),
            Err(error) => format!(
                "{NOT_PRINTED} ({error}). Read hooks/lib/rule-block.mjs in the claude-kit runtime and tell the maintainer."
            ),
        };
        Ok(Answer::pass().print(&format!("{message}\n")))
    }
}
