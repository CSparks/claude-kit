//! Evidence that another live session works a repo (hooks/live-sessions.mjs): commits landed inside a window, and dirty
//! paths this turn's writes ledger does not account for. Every reader fails open, and answers `None` when git did not
//! answer in time.

use std::path::Path;

use kit_base::exec::GIT_LIMIT_MS;
use kit_base::jspath::{self, Style};
use kit_base::{jstext, Env};
use kit_store::frameworks::turn_writes::{turn_start_ms, turn_writes};
use kit_store::turn_state::TurnStore;

use crate::framework_drift::safe_git::{in_checkout, submodule_checkout};
use crate::git_answer::{ask, Answer};

pub const LIVE_WINDOW_MIN: f64 = 30.0;
pub const ORIENT_WINDOW_MIN: f64 = 60.0;

const LOG_SCAN: &str = "-20";
const STATUS_PREFIX: usize = 3;
const MS_PER_MIN: f64 = 60_000.0;
const GITLINK_MODE: &str = "160000 ";
const LIST_STAGE: [&str; 3] = ["ls-files", "--stage", "-z"];
/// Status compares a submodule's commit and never enters its folder.
const STAY_OUT: &str = "--ignore-submodules=dirty";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Commit {
    pub sha: String,
    pub minutes: i64,
    pub author: String,
    pub subject: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Liveness {
    pub commit: Option<Commit>,
    pub dirty: Vec<String>,
    /// Git did not answer in time: an absent commit or an empty list does not mean none.
    pub unread: bool,
}

/// Whole minutes since the instant, `None` when it is unusable or in the future.
fn age_min(epoch_seconds: &str, now_ms: i64) -> Option<i64> {
    let ms = now_ms as f64 - epoch_seconds.parse::<f64>().ok()? * 1000.0;
    (ms.is_finite() && ms >= 0.0).then(|| (ms / MS_PER_MIN).round() as i64)
}

fn in_window(log: &str, window_min: f64, now_ms: i64) -> Vec<Commit> {
    log.split('\n')
        .filter_map(|line| {
            let mut fields = line.split('\0');
            let (sha, at) = (fields.next()?, fields.next()?);
            if sha.is_empty() || at.is_empty() {
                return None;
            }
            let minutes = age_min(at, now_ms).filter(|&m| (m as f64) < window_min)?;
            let author = fields.next().unwrap_or("").to_string();
            Some(Commit { sha: sha.to_string(), minutes, author, subject: fields.next().unwrap_or("").to_string() })
        })
        .collect()
}

/// Commits on HEAD authored inside the window, newest first.
pub fn recent_commits(root: &str, window_min: f64, now_ms: i64, env: &Env) -> Option<Vec<Commit>> {
    let log = ask(&["-C", root, "log", LOG_SCAN, "--format=%h%x00%at%x00%an%x00%s"], root, env, GIT_LIMIT_MS);
    (log != Answer::Unread).then(|| in_window(log.text(), window_min, now_ms))
}

/// True when every submodule `git status` would enter from this index, at any depth, passes the checkout check.
/// `list` is `ls-files` run in `dir`, a folder of the tree at `root`.
fn submodules_verified(root: &str, dir: &str, list: Answer, env: &Env) -> bool {
    let Answer::Read(staged) = list else { return false };
    staged.split('\0').filter(|record| record.starts_with(GITLINK_MODE)).filter_map(|record| record.split_once('\t')).all(|(_, path)| {
        let sub = jspath::join(Style::native(), &[dir, path]);
        // Status enters only a folder that holds a `.git`.
        if !Path::new(&jspath::join(Style::native(), &[&sub, ".git"])).exists() {
            return true;
        }
        let relative = jspath::relative(Style::native(), root, &sub);
        submodule_checkout(root, &relative).is_some_and(|paths| submodules_verified(root, &sub, in_checkout(&paths, &LIST_STAGE, env), env))
    })
}

/// The path of one `status --porcelain` line: the new name of a rename, without git's quotes.
fn status_path(line: &str) -> Option<&str> {
    if jstext::trim(line).is_empty() || line.len() <= STATUS_PREFIX {
        return None;
    }
    let path = line.get(STATUS_PREFIX..)?;
    let path = path.strip_prefix('"').unwrap_or(path);
    let path = path.strip_suffix('"').unwrap_or(path);
    path.rsplit(" -> ").next().filter(|p| !p.is_empty())
}

/// Dirty paths this turn's write ledger does not account for. Where a submodule fails the checkout check, its folder is
/// not entered and only its recorded commit is compared. Starts two gits and one per submodule.
pub fn foreign_dirty(root: &str, turns: &TurnStore, env: &Env) -> Option<Vec<String>> {
    let mine = turn_writes(turns, root, turn_start_ms(turns, root));
    let list = ask(&LIST_STAGE, root, env, GIT_LIMIT_MS);
    if list == Answer::Unread {
        return None;
    }
    let mut args = vec!["-C", root, "status", "--porcelain"];
    if !submodules_verified(root, root, list, env) {
        args.push(STAY_OUT);
    }
    let status = ask(&args, root, env, GIT_LIMIT_MS);
    (status != Answer::Unread).then(|| {
        status.text().split('\n').filter_map(status_path).filter(|path| !mine.iter().any(|m| m == path)).map(str::to_string).collect()
    })
}

/// The pre-edit verdict: the newest in-window commit and the foreign dirty paths.
pub fn liveness(root: &str, window_min: f64, now_ms: i64, turns: &TurnStore, env: &Env) -> Liveness {
    let commits = recent_commits(root, window_min, now_ms, env);
    let dirty = foreign_dirty(root, turns, env);
    let unread = commits.is_none() || dirty.is_none();
    Liveness { commit: commits.and_then(|c| c.into_iter().next()), dirty: dirty.unwrap_or_default(), unread }
}
