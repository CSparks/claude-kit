//! What a repo's working tree holds against HEAD: one `git status`, shared by the checks of an event.

use std::sync::Arc;

use crate::env::Env;
use crate::exec::git_try;
use crate::jstext;

const FAILURE_SHOWN: usize = 200;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Changed {
    /// Git's two letters: the index against HEAD, the file against the index. `??` is a file git does not know.
    pub index: char,
    pub worktree: char,
    /// Relative to the root, with `/`.
    pub path: String,
    /// The old path of a rename or copy.
    pub from: Option<String>,
}

fn parse(listing: &str) -> Vec<Changed> {
    let mut entries = listing.split('\0');
    let mut found = Vec::new();
    while let Some(entry) = entries.next() {
        let mut letters = entry.chars();
        let (Some(index), Some(worktree), Some(path)) = (letters.next(), letters.next(), entry.get(3..)) else { continue };
        let from = [index, worktree].iter().any(|letter| matches!(letter, 'R' | 'C')).then(|| entries.next().unwrap_or("").to_string());
        found.push(Changed { index, worktree, path: path.to_string(), from });
    }
    found
}

/// Every changed and untracked file of `root`, ignored ones left out. `Err` is a git that could not say, never a clean
/// tree. It is the state at the event's first question: a check that waits for a later one asks git itself.
pub fn tree_state(root: &str, env: &Env) -> Result<Arc<Vec<Changed>>, String> {
    if root.is_empty() {
        return Err("there is no repository here".to_string());
    }
    env.once("tree_state", root, |env| {
        let status = git_try(&["status", "--porcelain=v1", "-z", "--untracked-files=all"], root, env);
        if status.ok {
            return Ok(Arc::new(parse(&status.out)));
        }
        let said: String = jstext::trim(&status.out).chars().take(FAILURE_SHOWN).collect();
        Err(format!("git status failed in {root}: {said}"))
    })
}
