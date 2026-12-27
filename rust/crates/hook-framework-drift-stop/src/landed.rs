//! Which of a checkout's written files hold text that reached origin/main. The history is read once for all of them, and
//! what a commit holds of a file is asked of git once: it never changes.

use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{LazyLock, Mutex, PoisonError};

use hook_session_rules::framework_drift::safe_git::safe_git;
use hook_session_rules::git_answer::Answer;
use hook_session_rules::Host;
use kit_base::jspath::{self, Style};

use crate::writes::{normal_path, Writes};

/// The newest commits of a file that are looked into.
const COMMITS_READ: usize = 20;
const MS_PER_SECOND: i64 = 1000;
const MOST_ANSWERS: usize = 20_000;

/// The commits on origin/main from `since` (seconds) on, newest first: sha, author time and the files each changed. A
/// merge lists the files it settled itself.
fn commits(checkout: &str, since: i64, host: Host) -> Vec<(String, i64, HashSet<String>)> {
    let since = format!("--since={since}");
    let args = [
        "--no-optional-locks", "-c", "core.quotePath=false", "-C", checkout, "log", &since, "--format=%x01%H %at", "--name-only",
        "--no-renames", "-c", "origin/main",
    ];
    let listed = safe_git(&args, host);
    let commit = |entry: &str| {
        let mut rows = entry.lines().map(str::trim_end).filter(|row| !row.is_empty());
        let (sha, at) = rows.next()?.split_once(' ')?;
        Some((sha.to_string(), at.parse().ok()?, rows.map(str::to_string).collect()))
    };
    listed.text().split('\u{1}').filter_map(commit).collect()
}

/// Whether the file at `blob` (`<sha>:<path>`) holds `wanted`.
fn blob_holds(checkout: &str, blob: &str, wanted: &str, host: Host) -> bool {
    static KNOWN: LazyLock<Mutex<HashMap<(String, u64), bool>>> = LazyLock::new(Mutex::default);
    let lock = || KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    let mut hasher = DefaultHasher::new();
    wanted.hash(&mut hasher);
    let key = (blob.to_string(), hasher.finish());
    if let Some(known) = lock().get(&key) {
        return *known;
    }
    let Answer::Read(text) = safe_git(&["--no-optional-locks", "-C", checkout, "cat-file", "blob", blob], host) else { return false };
    let holds = text.replace("\r\n", "\n").contains(wanted);
    let mut known = lock();
    if known.len() >= MOST_ANSWERS {
        known.clear();
    }
    known.insert(key, holds);
    holds
}

/// Those of `files` (relative to `checkout`) whose written text a commit on origin/main holds, one that changed the file
/// and was authored at or after the write.
pub fn landed<'a>(checkout: &str, files: impl Iterator<Item = &'a String>, written: &Writes, host: Host) -> HashSet<&'a String> {
    let texts: Vec<(&String, i64, String)> = files
        .filter_map(|relative| {
            let file = normal_path(&jspath::join(Style::native(), &[checkout, relative]));
            let write = written.get(&file)?;
            let text = write.text(&file).replace("\r\n", "\n");
            (!text.is_empty()).then_some((relative, write.at_ms?.div_euclid(MS_PER_SECOND), text))
        })
        .collect();
    let Some(since) = texts.iter().map(|(_, at, _)| *at).min() else { return HashSet::new() };
    let commits = commits(checkout, since, host);
    texts
        .into_iter()
        .filter(|(relative, wrote_at, text)| {
            let changed = commits.iter().filter(|(_, _, files)| files.contains(*relative)).take(COMMITS_READ);
            changed.filter(|(_, at, _)| at >= wrote_at).any(|(sha, _, _)| blob_holds(checkout, &format!("{sha}:{relative}"), text, host))
        })
        .map(|(relative, _, _)| relative)
        .collect()
}
