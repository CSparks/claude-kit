//! Whether a caller may delete a file by shell (hooks/lib/owns-untracked-file.mjs): it is untracked and its bytes on
//! disk are exactly what this caller's Edit or Write left, with no other writer's tool having left them.

use kit_base::exec::git_try;
use kit_base::jspath::{join, Style};
use kit_base::Env;
use kit_store::tool_writes::{content_hash_variants, tool_write_proves};
use kit_store::turn_state::TurnStore;

/// Why a delete is refused.
pub mod refusal {
    pub const NO_WRITER: &str = "no-writer";
    pub const GLOB: &str = "glob";
    pub const MISSING: &str = "missing";
    pub const TRACKED: &str = "tracked";
    pub const UNRECORDED: &str = "unrecorded";
    pub const OTHER_WRITER: &str = "other-writer";
    pub const UNRESOLVED: &str = "unresolved";
    pub const SWEEP: &str = "sweep";
    pub const LIVE_WRITER: &str = "live-writer";
    pub const INCOMPLETE: &str = "incomplete";
}

const ANY_TIME_MS: i64 = 0;

/// Only git's own "did not match" answer proves the file untracked.
pub fn is_tracked(root: &str, rel: &str, env: &Env) -> bool {
    let found = git_try(&["--literal-pathspecs", "ls-files", "--error-unmatch", "--", rel], root, env);
    found.ok || !found.out.to_ascii_lowercase().contains("did not match any file")
}

/// Empty when the file's text is exactly what this writer's tool left and no other writer's tool left it too.
pub fn ledger_refusal(turns: &TurnStore, root: &str, rel: &str, writer: &str) -> &'static str {
    let hashes = content_hash_variants(root, rel);
    if !tool_write_proves(turns, root, rel, ANY_TIME_MS, &hashes, "", false) {
        return refusal::UNRECORDED;
    }
    if tool_write_proves(turns, root, rel, ANY_TIME_MS, &hashes, writer, false) { refusal::OTHER_WRITER } else { "" }
}

/// Empty when the caller may delete `rel`, else why not.
pub fn delete_refusal(turns: &TurnStore, root: &str, rel: &str, writer: &str, env: &Env) -> &'static str {
    if writer.is_empty() {
        return refusal::NO_WRITER;
    }
    if root.is_empty() || rel.is_empty() {
        return refusal::MISSING;
    }
    if rel.contains(['*', '?', '[', ']']) {
        return refusal::GLOB;
    }
    if !std::fs::symlink_metadata(join(Style::native(), &[root, rel])).is_ok_and(|meta| meta.is_file()) {
        return refusal::MISSING;
    }
    if is_tracked(root, rel, env) {
        return refusal::TRACKED;
    }
    ledger_refusal(turns, root, rel, writer)
}

pub fn owns_untracked_file(turns: &TurnStore, root: &str, rel: &str, writer: &str, env: &Env) -> bool {
    delete_refusal(turns, root, rel, writer, env).is_empty()
}
