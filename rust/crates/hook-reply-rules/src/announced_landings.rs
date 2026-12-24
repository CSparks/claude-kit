//! Which commits an earlier assistant reply of the session already named by sha (hooks/lib/announced-landings.mjs).

use crate::landed_commits::Commit;

/// Every 7 to 40 digit hex token of a text, lower-cased.
pub fn shas_in(_text: &str) -> Vec<String> {
    todo!()
}

/// The tokens of every assistant entry except the last, the reply being judged.
pub fn shas_named_before(_transcript_lines: &[&str]) -> Vec<String> {
    todo!()
}

/// The landings whose full sha no named token is a prefix of.
pub fn unannounced(_landed: Vec<Commit>, _named: &[String]) -> Vec<Commit> {
    todo!()
}

/// The landings whose sha the reply text names anywhere.
pub fn named_in_reply(_landed: Vec<Commit>, _reply: &str) -> Vec<Commit> {
    todo!()
}

/// `unannounced` against a transcript file; an unreadable one names nothing.
pub fn unannounced_in(_transcript_file: &str, _landed: Vec<Commit>) -> Vec<Commit> {
    todo!()
}
