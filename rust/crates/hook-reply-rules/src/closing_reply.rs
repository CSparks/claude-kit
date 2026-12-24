//! What is wrong with the closing reply of a turn (hooks/lib/closing-reply.mjs). A limit of
//! `stop_rules_config::NO_LIMIT` is never over.

use crate::stop_rules_config::ClosingLimits;

/// True for a message that asks for a long reply, or a turn opened with a slash command.
pub fn expand_asked(_last_user: &str) -> bool {
    todo!()
}

/// Each refuses the reply once: headings, or a first line that does not answer his question.
pub fn closing_problems(_reply: &str, _last_user: &str) -> Vec<String> {
    todo!()
}

/// Each only nudges toward concision.
pub fn length_overages(_reply: &str, _limits: &ClosingLimits) -> Vec<String> {
    todo!()
}

/// The lines telling the writer how to fix a refused reply.
pub fn shortening(_last_user: &str) -> Vec<String> {
    todo!()
}

/// The line that states the shape before the reply is written.
pub fn shape_hint(_limits: &ClosingLimits) -> String {
    todo!()
}

pub fn concision_nudge(_overages: &[String], _limits: &ClosingLimits) -> Vec<String> {
    todo!()
}
