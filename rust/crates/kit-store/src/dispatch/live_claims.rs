//! The claims of other live sessions that still stand (hooks/lib/live-claims.mjs).

use std::cell::OnceCell;
use std::collections::HashMap;

use serde_json::Value;

use crate::agent_claims::own_standing_claim;
use crate::checkout_holder::HOLDER_WINDOW_MS;
use crate::frameworks::turn_writes::session_write_heads;
use crate::session_overlap::{self, Overlap, OverlapQuery};
use crate::tool_writes::{clean_writers, writer_session};

/// `contentHashOf(tree, file)` of hooks/lib/shell-snapshot.mjs, which lives above this crate; empty when unreadable.
pub type ContentHash<'a> = &'a dyn Fn(&str, &str) -> String;

/// [`session_overlap::overlapping_holders`] minus the void claims; `agent` is the calling subagent or empty.
pub fn overlapping_holders(query: &OverlapQuery, agent: &str, content_hash: ContentHash) -> std::io::Result<Vec<Overlap>> {
    let OverlapQuery { holders, turns, tree, now_ms, env, .. } = *query;
    let mut found = Vec::new();
    // An agent's own standing claim, made under any session id, voids another session's hold.
    let claimants = OnceCell::new();
    let own = |file: &str| {
        let claimants = claimants.get_or_init(|| holders.live_claimants(tree, now_ms, false).unwrap_or_default());
        own_standing_claim(claimants, tree, agent, file, env)
    };
    for Overlap { holder, files } in session_overlap::overlapping_holders_but(query, &own)? {
        let session = holder.get("session").and_then(Value::as_str).unwrap_or("").to_string();
        let heads = session_write_heads(turns, tree, &session);
        let headless: Vec<String> = files.iter().filter(|f| heads.get(*f).is_none_or(String::is_empty)).cloned().collect();
        let seen: HashMap<String, i64> = holders.note_legacy_claims(tree, &session, &headless, now_ms).into_iter().collect();
        let produced_by_another = |file: &str| {
            let hash = content_hash(tree, file);
            !hash.is_empty() && clean_writers(turns, tree, file, &hash).iter().any(|w| writer_session(w) != session)
        };
        let standing: Vec<String> = files
            .into_iter()
            .filter(|f| {
                let lapsed = seen.get(f).is_some_and(|first| now_ms - first >= HOLDER_WINDOW_MS);
                !produced_by_another(f) && !lapsed
            })
            .collect();
        if !standing.is_empty() {
            found.push(Overlap { holder, files: standing });
        }
    }
    Ok(found)
}
