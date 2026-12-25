//! Git work a person has begun in the data repo and not finished. A commit or a move of the branch would take conflict
//! markers for the store's text, so the sync waits until it is over.

use std::path::Path;

use hook_file_rules::git_refs::git_dirs;

use crate::git::{failed, Failure, Repo};

/// What git keeps in the work tree's own git folder while the work goes on.
const MARKS: [(&str, &str); 9] = [
    ("rebase-merge", "a rebase"),
    ("rebase-apply", "a rebase or a git am"),
    ("MERGE_HEAD", "a merge"),
    ("CHERRY_PICK_HEAD", "a cherry-pick"),
    ("REVERT_HEAD", "a revert"),
    ("sequencer", "a cherry-pick or revert of several commits"),
    ("BISECT_START", "a bisect"),
    ("BISECT_LOG", "a bisect"),
    ("BISECT_HEAD", "a bisect"),
];
/// The exit code of `git symbolic-ref -q` for a HEAD that names a commit.
const DETACHED: i32 = 1;

/// Fails while such work is open. It writes nothing, the index included.
pub fn none_open(repo: &Repo) -> Result<(), Failure> {
    let dirs = git_dirs(repo.root).ok_or_else(|| failed("git", format!("{} has no git folder", repo.root)))?;
    let is_there = |name: &str| !matches!(Path::new(&dirs.own).join(name).try_exists(), Ok(false));
    let open = |what: String| {
        failed("unfinished", format!("{what} in {}, so the sync leaves it alone. Finish it or abort it there (`git status` names the step); the next Stop after that syncs by itself", repo.root))
    };
    if let Some((_, what)) = MARKS.iter().find(|(name, _)| is_there(name)) {
        return Err(open(format!("{what} is not finished")));
    }
    let head = repo.run(&["symbolic-ref", "-q", "HEAD"]);
    match head.code {
        0 if head.text().starts_with("refs/heads/") => {}
        0 | DETACHED => return Err(open("HEAD is on no branch".to_string())),
        _ => return Err(failed("git", format!("git symbolic-ref failed: {}", head.err))),
    }
    let listed = repo.need(&["ls-files", "--unmerged", "-z"])?;
    let mut files: Vec<&str> = listed.split('\0').filter_map(|entry| Some(entry.split_once('\t')?.1)).collect();
    files.dedup();
    if files.is_empty() { Ok(()) } else { Err(open(format!("unmerged files ({}) lie", files.join(", ")))) }
}
