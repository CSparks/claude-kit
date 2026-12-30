//! Where `current` leads, forward and back.

use kit_base::jspath::realpath;
use kit_base::published_link::{current_sha, point_at};

use crate::export::persist;
use crate::faulty::{fault_of, list_of};
use crate::places::{current, exists, join, previous, record_previous};
use crate::seal::UNCHANGED;

/// Makes `current` lead to the copy `sha`. The copy it leaves is recorded before that, with the one left before it behind it
/// until `current` has moved, so a run that dies between the two loses no way back. On a failure that says so `current` leads
/// where it did.
pub fn lead_to(runtime: &str, sha: &str) -> Result<(), String> {
    let copy = join(&[runtime, sha]);
    if !exists(&copy) {
        return Err(format!("there is no published copy {sha}; `current` is unchanged"));
    }
    let (leaves, left) = (current_sha(runtime), previous(runtime));
    let moves = !leaves.is_empty() && leaves != sha;
    if moves {
        record_previous(runtime, &[&leaves, &left]).map_err(|why| format!("{UNCHANGED}: {leaves}, the copy it would leave, cannot be recorded: {why}"))?;
    }
    let moved = persist(|| point_at(&copy));
    if moves {
        // The record of two copies is read right in both cases; an older kit reads only one of a single copy.
        let _ = record_previous(runtime, &[if moved.is_ok() { &leaves } else { &left }]);
    }
    moved.map_err(|why| format!("`current` cannot be moved to {sha} and is unchanged: {why}"))?;
    if realpath(&current(runtime)) != realpath(&copy) {
        return Err(format!("`current` was moved to {sha} and leads elsewhere: another program moved it meanwhile"));
    }
    Ok(())
}

/// The lists of faulty copies a step back goes by: the checkout's when one is named, else those of the copy `current` leads to
/// and of the one it would go to.
pub fn lists(runtime: &str, repo: Option<&str>) -> Vec<String> {
    let copies = || [current(runtime), join(&[runtime, &previous(runtime)])].map(|copy| list_of(&copy)).into_iter().filter(|list| exists(list)).collect();
    repo.map_or_else(copies, |repo| vec![list_of(repo)])
}

/// The copy `current` left last, when it can be gone back to and none of `lists` marks it as faulty.
pub fn way_back(runtime: &str, lists: &[String]) -> Result<String, String> {
    let sha = previous(runtime);
    if sha.is_empty() || !exists(&join(&[runtime, &sha])) {
        let named = if sha.is_empty() { "none recorded" } else { &sha };
        return Err(format!("no earlier published copy to go back to ({named}); `current` is unchanged"));
    }
    for list in lists {
        if let Some(fault) = fault_of(list, &sha)? {
            return Err(format!("{sha}, the copy `current` left, is marked as faulty: {fault}; `current` is unchanged. Publish a good commit instead"));
        }
    }
    Ok(sha)
}
