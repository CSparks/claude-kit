//! The landing receipt's lines (hooks/lib/receipt-lines.mjs).

use kit_base::Env;

use crate::js::clip;
use crate::landed_commits::{commit_state, Commit};

const SUBJECT_MAX: usize = 100;

/// The two forms the landing check accepts, as the reply must carry one of them.
pub const FILL_LINE: &str = "UAT / no-test (fill one): \"To try: <what the maintainer can try as a user>\" as a line of its own, or \"[no-test: <reason>]\"";

/// `  <sha> <subject> | <ticket ids or "no ticket cited"> | <push state>`; runs git for the state.
pub fn commit_line(root: &str, commit: &Commit, env: &Env) -> String {
    let tickets = if commit.ids.is_empty() { "no ticket cited".to_string() } else { commit.ids.join(", ") };
    let subject = clip(&commit.subject, SUBJECT_MAX);
    format!("  {} {subject} | {tickets} | {}", commit.short_sha, commit_state(root, &commit.sha, env))
}

#[cfg(test)]
mod tests {
    use super::FILL_LINE;
    use crate::open_bug_handover::has_uat_line;

    #[test]
    fn the_line_shown_is_one_the_landing_check_accepts() {
        let shown = FILL_LINE.split('"').nth(1).expect("a quoted form");
        let filled = shown.replace("<what the maintainer can try as a user>", "open the demo and roll into the harbour");
        assert_eq!(filled, "To try: open the demo and roll into the harbour");
        assert!(has_uat_line(&format!("The harbour is in.\n\n{filled}")));
        assert!(!has_uat_line("You can try this in the next playable copy: roll into the harbour."));
    }
}
