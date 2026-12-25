//! The files of the commits made in a repo while a call ran, told from HEAD's log. Only `git commit` adds a line of its
//! own kind there: what a pull, merge, rebase, checkout or cherry-pick brought in was written by others.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use kit_base::exec::git_try;
use kit_base::repo_fs::index_file;
use kit_base::Env;

/// The text git writes after the tab: `commit: x`, `commit (amend): x`, `commit (initial): x`.
const MADE: [&str; 3] = ["commit:", "commit (amend):", "commit (initial):"];

/// HEAD's log lies beside the index; it need not exist.
fn head_log(root: &str) -> Option<PathBuf> {
    Some(Path::new(&index_file(root)?).with_file_name("logs").join("HEAD"))
}

pub(crate) fn log_length(root: &str) -> u64 {
    head_log(root).and_then(|log| fs::metadata(log).ok()).map_or(0, |meta| meta.len())
}

/// The commits logged past `from`.
fn made_since(root: &str, from: u64) -> Option<Vec<String>> {
    let mut log = File::open(head_log(root)?).ok()?;
    let mut added = String::new();
    log.seek(SeekFrom::Start(from)).ok()?;
    log.read_to_string(&mut added).ok()?;
    let sha = |line: &str| {
        let (head, what) = line.split_once('\t')?;
        MADE.iter().any(|made| what.starts_with(made)).then(|| head.split(' ').nth(1).map(str::to_string))?
    };
    Some(added.lines().filter_map(sha).collect())
}

/// Every path the commits made since the log was `from` long changed. Git is asked only when there is such a commit.
pub(crate) fn committed_since(root: &str, from: u64, env: &Env) -> Result<HashSet<String>, String> {
    let made = made_since(root, from).unwrap_or_default();
    if made.is_empty() {
        return Ok(HashSet::new());
    }
    let mut args = vec!["log", "--no-walk", "--no-renames", "--name-only", "--format=", "-z"];
    args.extend(made.iter().map(String::as_str));
    let listed = git_try(&args, root, env);
    if !listed.ok {
        return Err(format!("git log failed in {root}: {}", listed.out.trim()));
    }
    Ok(listed.out.split(['\0', '\n']).filter(|path| !path.is_empty()).map(str::to_string).collect())
}
