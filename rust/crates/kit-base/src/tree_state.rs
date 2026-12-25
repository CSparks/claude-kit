//! What a repo's working tree holds against HEAD: one `git status`, shared by the checks of an event and by
//! events that came together.

use std::sync::Arc;

use crate::env::Env;
use crate::exec::git_try;
use crate::jstext;
use crate::shared_run::SharedRuns;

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

type State = Result<Arc<Vec<Changed>>, String>;

fn ask_git(root: &str, env: &Env) -> State {
    let status = git_try(&["status", "--porcelain=v1", "-z", "--untracked-files=all"], root, env);
    if status.ok {
        return Ok(Arc::new(parse(&status.out)));
    }
    let said: String = jstext::trim(&status.out).chars().take(FAILURE_SHOWN).collect();
    Err(format!("git status failed in {root}: {said}"))
}

/// The repo, and every variable that can change what git says of it.
fn key_of(root: &str, env: &Env) -> String {
    let steers = |name: &str| {
        let name = name.to_uppercase();
        name.starts_with("GIT_") || ["PATH", "HOME", "USERPROFILE", "XDG_CONFIG_HOME"].contains(&name.as_str())
    };
    let settings: String = env.iter().filter(|(name, _)| steers(name)).map(|(name, value)| format!("\0{name}={value}")).collect();
    format!("{root}{settings}")
}

/// Every changed and untracked file of `root`, ignored ones left out. `Err` is a git that could not say, never a clean
/// tree. It is the state at some moment between the start of the event and this question: a check that waits for a later
/// one asks git itself.
///
/// Events of any session share one `git status` that began after each of them did. One begun earlier could have missed
/// what the call of a later event wrote, so that event never gets it.
pub fn tree_state(root: &str, env: &Env) -> State {
    static RUNS: SharedRuns<State> = SharedRuns::new();
    if root.is_empty() {
        return Err("there is no repository here".to_string());
    }
    env.once("tree_state", root, |env| match env.facts() {
        Some(event) => RUNS.get(&key_of(root, env), event.began, || ask_git(root, env)),
        None => ask_git(root, env),
    })
}
