//! The landing receipt's lines (hooks/lib/receipt-lines.mjs).

use kit_base::Env;

use crate::js::clip;
use crate::landed_commits::{commit_state, Commit};

const SUBJECT_MAX: usize = 100;

pub const FILL_LINE: &str = "UAT / no-test (fill one): <what the maintainer can try as a user, or [no-test: <reason>]>";

/// `  <sha> <subject> | <ticket ids or "no ticket cited"> | <push state>`; runs git for the state.
pub fn commit_line(root: &str, commit: &Commit, env: &Env) -> String {
    let tickets = if commit.ids.is_empty() { "no ticket cited".to_string() } else { commit.ids.join(", ") };
    let subject = clip(&commit.subject, SUBJECT_MAX);
    format!("  {} {subject} | {tickets} | {}", commit.short_sha, commit_state(root, &commit.sha, env))
}
