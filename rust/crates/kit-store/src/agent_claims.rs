//! One file, one writer, across every live agent of a checkout (hooks/lib/agent-claims.mjs).

use kit_base::Env;

use crate::checkout_holder::{Entry, Holders};

/// Is the claimant this writer: by agent id for a subagent, by session for the main thread.
pub fn same_writer(claimant: &Entry, session: &str, agent: &str) -> bool {
    todo!()
}

pub fn own_standing_claim(holders: &Holders, tree: &str, agent: &str, rel: &str, now_ms: i64, env: &Env) -> bool {
    todo!()
}

/// Other live writers whose standing claim covers `rel`.
pub fn claim_conflicts(holders: &Holders, tree: &str, session: &str, agent: &str, rel: &str, now_ms: i64, env: &Env) -> Vec<Entry> {
    todo!()
}

pub fn describe_writer(claimant: &Entry) -> String {
    todo!()
}

pub fn claim_message(rel: &str, tree: &str, claimants: &[Entry], footer: &str, main_thread: bool) -> String {
    todo!()
}
