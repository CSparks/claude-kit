//! The per-file test of two sessions writing one checkout (hooks/lib/session-overlap.mjs).

use std::collections::HashSet;

use kit_base::Env;

use crate::checkout_holder::{Entry, Holders};
use crate::turn_state::TurnStore;

/// `authoredByOther` of hooks/lib/kit-script-writes.mjs, which lives above this crate: `(tree, file, session)`.
pub type AuthoredByOther<'a> = &'a dyn Fn(&str, &str, &str) -> bool;

#[derive(Clone, Debug)]
pub struct Overlap {
    pub holder: Entry,
    pub files: Vec<String>,
}

/// Of `files`, those changed against HEAD or not tracked.
pub fn still_dirty(tree: &str, files: &[String], env: &Env) -> HashSet<String> {
    todo!()
}

/// Was the write made at `wrote_at_head` committed since; an empty head keeps the hold.
pub fn committed_since(tree: &str, file: &str, wrote_at_head: &str, env: &Env) -> bool {
    todo!()
}

pub struct OverlapQuery<'a> {
    pub holders: &'a Holders,
    pub turns: &'a TurnStore,
    pub tree: &'a str,
    pub session: &'a str,
    pub paths: &'a [String],
    pub now_ms: i64,
    pub env: &'a Env,
    pub authored_by_other: AuthoredByOther<'a>,
}

/// Every other live session whose uncommitted files touch the paths.
pub fn overlapping_holders(query: &OverlapQuery) -> Vec<Overlap> {
    todo!()
}

/// The lines a block message prints for those sessions.
pub fn overlap_lines(found: &[Overlap], now_ms: i64) -> Vec<String> {
    todo!()
}
