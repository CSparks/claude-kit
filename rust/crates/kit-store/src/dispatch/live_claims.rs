//! The claims of other live sessions that still stand (hooks/lib/live-claims.mjs).

use crate::session_overlap::{Overlap, OverlapQuery};

/// `contentHashOf(tree, file)` of hooks/lib/shell-snapshot.mjs, which lives above this crate; empty when unreadable.
pub type ContentHash<'a> = &'a dyn Fn(&str, &str) -> String;

/// [`crate::session_overlap::overlapping_holders`] minus the void claims; `agent` is the calling subagent or empty.
pub fn overlapping_holders(query: &OverlapQuery, agent: &str, content_hash: ContentHash) -> Vec<Overlap> {
    todo!()
}
