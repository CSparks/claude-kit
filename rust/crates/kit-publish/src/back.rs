//! Where `current` leads, forward and back.

use kit_base::jspath::realpath;
use kit_base::published_link::{current_sha, point_at};

use crate::export::persist;
use crate::faulty::fault_of;
use crate::places::{current, exists, join, previous, record_previous};
use crate::seal::UNCHANGED;

/// Makes `current` lead to the copy `sha`, its last step. The copy it leaves is recorded before that, and the record is put
/// back when it stays. On a failure that says so `current` leads where it did.
pub fn lead_to(runtime: &str, sha: &str) -> Result<(), String> {
    let copy = join(&[runtime, sha]);
    if !exists(&copy) {
        return Err(format!("there is no published copy {sha}; `current` is unchanged"));
    }
    let (leaves, left) = (current_sha(runtime), previous(runtime));
    let moves = !leaves.is_empty() && leaves != sha;
    if moves {
        record_previous(runtime, &leaves).map_err(|why| format!("{UNCHANGED}: {leaves}, the copy it would leave, cannot be recorded: {why}"))?;
    }
    if let Err(why) = persist(|| point_at(&copy)) {
        let restored = if moves { record_previous(runtime, &left) } else { Ok(()) };
        let rest = restored.err().map_or_else(String::new, |why| format!("; the way back is lost: {why}"));
        return Err(format!("`current` cannot be moved to {sha} and is unchanged: {why}{rest}"));
    }
    if realpath(&current(runtime)) != realpath(&copy) {
        return Err(format!("`current` was moved to {sha} and leads elsewhere: another program moved it meanwhile"));
    }
    Ok(())
}

/// The copy `current` left last, when it can be gone back to; the checkout `repo` says which ones are faulty.
pub fn way_back(runtime: &str, repo: &str) -> Result<String, String> {
    let sha = previous(runtime);
    if sha.is_empty() || !exists(&join(&[runtime, &sha])) {
        let named = if sha.is_empty() { "none recorded" } else { &sha };
        return Err(format!("no earlier published copy to go back to ({named}); `current` is unchanged"));
    }
    match fault_of(repo, &sha)? {
        Some(fault) => Err(format!("{sha}, the copy `current` left, is marked as faulty: {fault}; `current` is unchanged. Publish a good commit instead")),
        None => Ok(sha),
    }
}
