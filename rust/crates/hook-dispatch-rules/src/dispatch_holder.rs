//! The `checkout-holder` check of the dispatch gate (hooks/dispatch-holder.mjs).

use std::io;

use kit_store::checkout_holder::{Beat, Holders};
use kit_store::dispatch::live_claims::{overlapping_holders, ContentHash};
use kit_store::session_overlap::{overlap_lines, OverlapQuery};

pub const HOLDER_CHECK: &str = "checkout-holder";

/// Records an allowed writer dispatch as the session's hold; a gate dry run records nothing.
pub fn register_writer(holders: &Holders, beat: &Beat, dry_run: bool) {
    if !dry_run {
        holders.beat(beat);
    }
}

/// The refusal when another live session has uncommitted changes to a file in `query.paths` (empty when the brief
/// declares none).
pub fn holder_block(query: &OverlapQuery, content_hash: ContentHash, footer: &str) -> io::Result<Option<String>> {
    let found = overlapping_holders(query, "", content_hash)?;
    if found.is_empty() {
        return Ok(None);
    }
    let mut lines = vec![
        "BLOCKED: another live session has uncommitted changes to files this writer declares (KIT-D155).".to_string(),
        format!("  tree: {}", query.tree),
    ];
    lines.extend(overlap_lines(&found, query.now_ms));
    lines.extend([
        String::new(),
        "Two sessions writing one file lose work. Wait until that session commits those files, or declare [paths:] that avoid them.".to_string(),
        "Sessions on other files raise no flag here.".to_string(),
        String::new(),
        footer.to_string(),
    ]);
    Ok(Some(lines.join("\n")))
}
