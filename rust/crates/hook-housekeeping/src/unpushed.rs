//! How many commits no remote has. Git is asked once per state of the branches, the remote refs and the config.

use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::Path;
use std::sync::{LazyLock, Mutex, PoisonError};

use hook_core::Call;
use hook_file_rules::git_refs::{files_answer, git_dirs};
use kit_base::exec::git_try;

const MOST_KEPT: usize = 256;

fn hash_refs(folder: &Path, into: &mut DefaultHasher) {
    let mut entries: Vec<_> = fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path()).collect();
    entries.sort();
    for path in entries {
        path.hash(into);
        if path.is_dir() {
            hash_refs(&path, into);
        } else {
            fs::read(&path).unwrap_or_default().hash(into);
        }
    }
}

/// `None` when the files cannot tell, so that git is asked every time.
fn state(call: &Call, root: &str) -> Option<u64> {
    let dirs = git_dirs(root).filter(|dirs| files_answer(&call.env) && !dirs.refs_need_git())?;
    let at = Path::new(&dirs.common);
    let mut all = DefaultHasher::new();
    for folder in ["refs/heads", "refs/remotes"] {
        hash_refs(&at.join(folder), &mut all);
    }
    for file in ["packed-refs", "config"] {
        fs::read(at.join(file)).unwrap_or_default().hash(&mut all);
    }
    Some(all.finish())
}

/// `None` when git failed.
fn ask(call: &Call, root: &str, enough: usize) -> Option<usize> {
    let git = |args: &[&str]| Some(git_try(args, root, &call.env)).filter(|done| done.ok).map(|done| done.out);
    let count = git(&["log", "--branches", "--not", "--remotes", "--oneline"])?.lines().count();
    // A repo with no remote has nothing to push to, so the remote is asked only once enough commits are found.
    if count >= enough && git(&["remote"])?.trim().is_empty() {
        return Some(0);
    }
    Some(count)
}

/// The commits a push would take, 0 for a repo with no remote that holds `enough` of them.
pub fn count(call: &Call, root: &str, enough: usize) -> usize {
    static KEPT: LazyLock<Mutex<HashMap<String, (u64, usize)>>> = LazyLock::new(Mutex::default);
    let kept = || KEPT.lock().unwrap_or_else(PoisonError::into_inner);
    let now = state(call, root);
    if let Some((then, count)) = kept().get(root) {
        if Some(*then) == now {
            return *count;
        }
    }
    let Some(found) = ask(call, root, enough) else { return 0 };
    if let Some(now) = now {
        let mut kept = kept();
        if kept.len() >= MOST_KEPT {
            kept.clear();
        }
        kept.insert(root.to_string(), (now, found));
    }
    found
}
