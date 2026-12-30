//! Where `current` leads, forward and back.

use kit_base::jspath::realpath;
use kit_base::published_link::point_at;

use crate::export::persist;
use crate::places::{current, current_sha, exists, join, previous, record_previous};

/// Makes `current` lead to the copy `sha` and records the one it left. On a failure that says so it leads where it did.
pub fn lead_to(runtime: &str, sha: &str) -> Result<(), String> {
    let copy = join(&[runtime, sha]);
    if !exists(&copy) {
        return Err(format!("there is no published copy {sha}; `current` is unchanged"));
    }
    let left = current_sha(runtime);
    persist(|| point_at(&copy)).map_err(|why| format!("`current` cannot be moved to {sha} and is unchanged: {why}"))?;
    if realpath(&current(runtime)) != realpath(&copy) {
        return Err(format!("`current` was moved to {sha} and leads elsewhere: another program moved it meanwhile"));
    }
    if left.is_empty() || left == sha {
        return Ok(());
    }
    record_previous(runtime, &left).map_err(|why| format!("`current` leads to {sha}, but {left}, the copy it left, cannot be recorded: {why}"))
}

/// Moves `current` to the copy it left last and gives its sha; a second call returns.
pub fn go_back(runtime: &str) -> Result<String, String> {
    let sha = previous(runtime);
    if sha.is_empty() || !exists(&join(&[runtime, &sha])) {
        let named = if sha.is_empty() { "none recorded" } else { &sha };
        return Err(format!("no earlier published copy to go back to ({named}); `current` is unchanged"));
    }
    lead_to(runtime, &sha).map(|()| sha)
}
