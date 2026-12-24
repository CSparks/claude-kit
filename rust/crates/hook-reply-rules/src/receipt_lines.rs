//! The landing receipt's lines (hooks/lib/receipt-lines.mjs).

use kit_base::Env;

use crate::landed_commits::Commit;

pub const FILL_LINE: &str = "UAT / no-test (fill one): <what the maintainer can try as a user, or [no-test: <reason>]>";

/// `  <sha> <subject> | <ticket ids or "no ticket cited"> | <push state>`; runs git for the state.
pub fn commit_line(_root: &str, _commit: &Commit, _env: &Env) -> String {
    todo!()
}
