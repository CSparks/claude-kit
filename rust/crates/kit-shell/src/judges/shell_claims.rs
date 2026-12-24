//! Which of the paths a shell call removed or moved the calling writer may claim (hooks/lib/shell-claims.mjs). A path
//! another live writer holds a standing claim on is never credited to the caller, and a move whose source another writer
//! holds moves that claim with the file.

use std::collections::HashSet;

use kit_base::Env;
use kit_store::agent_claims::same_writer;
use kit_store::checkout_holder::Holders;
use kit_store::session_overlap::committed_since;
use serde_json::Value;

#[derive(Clone, Copy)]
pub struct Claimable<'a> {
    pub holders: &'a Holders,
    pub tree: &'a str,
    pub session: &'a str,
    pub agent: &'a str,
    /// Every path the call removed or moved, both sides of a move.
    pub paths: &'a [String],
    /// The renames among them, as `(dest, orig)`.
    pub moves: &'a [(String, String)],
    pub now_ms: i64,
    pub env: &'a Env,
}

/// The paths of the call the caller may claim: none when the registry cannot be read whole, since an unseen claim may
/// hold any of them (KIT-D217).
pub fn claimable_paths(call: &Claimable) -> Vec<String> {
    let Ok(claimants) = call.holders.live_claimants(call.tree, call.now_ms, true) else { return Vec::new() };
    let others: Vec<_> = claimants.iter().filter(|c| !same_writer(c, call.session, call.agent)).collect();
    let held_elsewhere = |rel: &str| {
        others.iter().any(|c| {
            let head = c.get("claims").and_then(Value::as_object).and_then(|claims| claims.get(rel));
            head.is_some_and(|head| !committed_since(call.tree, rel, head.as_str().unwrap_or(""), call.env))
        })
    };
    let follows_holder: HashSet<&str> = call
        .moves
        .iter()
        .filter(|(_, orig)| held_elsewhere(orig))
        .flat_map(|(dest, orig)| [dest.as_str(), orig.as_str()])
        .collect();
    call.paths.iter().filter(|rel| !follows_holder.contains(rel.as_str()) && !held_elsewhere(rel)).cloned().collect()
}
