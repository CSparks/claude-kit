//! Git's answers about a repository's commits, kept while its refs and config stay as they are: a stop after one that
//! asked starts git for the working files alone.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, PoisonError};

use hook_file_rules::git_refs::git_dirs;
use hook_session_rules::framework_drift::safe_git::{safe_git, verified_git_dir};
use hook_session_rules::framework_pin::state::{working_tree, WorkingTree};
use hook_session_rules::git_answer::Answer;
use hook_session_rules::Host;

const MOST_KEPT: usize = 256;

/// What the refs of `checkout` are now, None where they are not plain files.
fn refs_now(checkout: &str) -> Option<u64> {
    git_dirs(checkout).filter(|dirs| !dirs.refs_need_git()).map(|dirs| dirs.state())
}

/// The answer to `question`, which depends on the commits of `checkout` and on no file of it. Only what git said is kept.
pub fn kept(checkout: &str, question: &str, ask: impl FnOnce() -> Answer) -> Answer {
    static KEPT: LazyLock<Mutex<HashMap<String, (u64, String)>>> = LazyLock::new(Mutex::default);
    let lock = || KEPT.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(refs) = refs_now(checkout) else { return ask() };
    let key = format!("{checkout}\0{question}");
    if let Some((_, said)) = lock().get(&key).filter(|(then, _)| *then == refs) {
        return Answer::Read(said.clone());
    }
    let answer = ask();
    // A ref that moved while git read belongs to neither state for sure.
    if let Answer::Read(said) = &answer {
        if refs_now(checkout) == Some(refs) {
            let mut all = lock();
            if all.len() >= MOST_KEPT {
                all.clear();
            }
            all.insert(key, (refs, said.clone()));
        }
    }
    answer
}

/// A `git log` of `checkout` with `args`, by the hardened git.
pub fn log(checkout: &str, args: &[&str], host: Host) -> Answer {
    if !verified_git_dir(checkout) {
        return Answer::Failed;
    }
    kept(checkout, &args.join("\0"), || safe_git(args, host))
}

/// The edits and local commits of the checkout at `path` (absolute); empty for a checkout git is not run in.
pub fn unlanded_work(path: &str, host: Host) -> WorkingTree {
    working_tree(path, "all", &|args| if args.contains(&"log") { log(path, args, host) } else { safe_git(args, host) })
}
