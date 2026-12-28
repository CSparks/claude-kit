//! One framework checkout's work that origin/main does not hold, read through `safe_git` only
//! (framework-drift/state.mjs).

use kit_base::jspath::{self, Style};
use kit_base::jstext;

use super::safe_git::{safe_git, verified_git_dir};
use crate::framework_pin::state::{working_tree, WorkingTree, UNLANDED_COMMITS};
use crate::git_answer::Answer;
use crate::Host;

const AGE_SAMPLE_FILES: usize = 60;
const MS_PER_SECOND: f64 = 1000.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Stash {
    pub reference: String,
    pub subject: String,
    pub at_ms: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Drift {
    pub path: String,
    pub tracked_edits: Vec<String>,
    pub untracked: Vec<String>,
    pub local_commits: Vec<String>,
    pub stashes: Vec<Stash>,
    /// The oldest of the sampled edit times, the local commits and the stashes.
    pub since_ms: Option<f64>,
    pub drifted: bool,
    /// The checkout failed the safety check and git was not run.
    pub unverified: bool,
    /// A git call ran past its limit: an empty list does not mean none.
    pub unread: bool,
}

fn lines(text: &str) -> impl Iterator<Item = &str> {
    text.split('\n').map(|line| line.trim_end_matches(jstext::is_space)).filter(|line| !line.is_empty())
}

fn ms(seconds: &str) -> f64 {
    seconds.parse::<f64>().map_or(f64::NAN, |s| s * MS_PER_SECOND)
}

fn stashes(out: &str) -> Vec<Stash> {
    lines(out)
        .map(|row| {
            let mut fields = row.split('\t');
            let reference = fields.next().unwrap_or("").to_string();
            let at_ms = ms(fields.next().unwrap_or(""));
            Stash { reference, subject: fields.next().unwrap_or("").to_string(), at_ms }
        })
        .collect()
}

fn commit_times(path: &str, count: usize, host: Host) -> Vec<f64> {
    if count == 0 {
        return Vec::new();
    }
    let out = safe_git(&[&["--no-optional-locks", "-C", path, "log", "--format=%ct"], &UNLANDED_COMMITS[..]].concat(), host);
    lines(out.text()).map(ms).collect()
}

/// The edits and local commits of the checkout at `path` (absolute), without the stashes and ages of [`read_drift`];
/// empty for a checkout git is not run in. Starts two gits.
pub fn unlanded_work(path: &str, host: Host) -> WorkingTree {
    working_tree(path, "all", &|args| safe_git(args, host))
}

/// `path` is absolute.
pub fn read_drift(path: &str, host: Host) -> Drift {
    if !verified_git_dir(path) {
        return Drift { path: path.to_string(), unverified: true, ..Drift::default() };
    }
    let tree = working_tree(path, "all", &|args| safe_git(args, host));
    let listed = safe_git(&["--no-optional-locks", "-C", path, "stash", "list", "--format=%gd%x09%ct%x09%gs"], host);
    let unread = tree.unread || listed == Answer::Unread;
    let stashes = stashes(listed.text());
    let file_times = tree.tracked_edits.iter().chain(&tree.untracked).take(AGE_SAMPLE_FILES).filter_map(|rel| {
        std::fs::metadata(jspath::join(Style::native(), &[path, rel])).ok().map(|m| kit_base::stat_cache::mtime_ms(&m))
    });
    let since_ms = file_times
        .chain(commit_times(path, tree.local_commits.len(), host))
        .chain(stashes.iter().map(|s| s.at_ms))
        .filter(|t| t.is_finite())
        .reduce(f64::min);
    let drifted = !(tree.tracked_edits.is_empty() && tree.untracked.is_empty() && tree.local_commits.is_empty() && stashes.is_empty());
    Drift { path: path.to_string(), tracked_edits: tree.tracked_edits, untracked: tree.untracked, local_commits: tree.local_commits, stashes, since_ms, drifted, unverified: false, unread }
}
