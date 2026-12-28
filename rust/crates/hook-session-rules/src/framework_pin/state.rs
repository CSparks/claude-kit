//! What a consumer's framework submodule looks like now, read with git only (framework-pin/state.mjs). No read
//! refreshes an index, and git runs in the submodule only when its git paths and config pass.

use kit_base::{jstext, Env};

use super::submodule::gitlink_of;
use crate::framework_drift::safe_git::{in_checkout, submodule_checkout};
use crate::git_answer::Answer;

const ORIGIN_MAIN: &str = "origin/main";
/// The `log` arguments that list the commits of `HEAD` and the local branches that origin/main does not hold, matched by
/// their patches: one pushed there under another id is not listed.
pub const UNLANDED_COMMITS: [&str; 4] = ["--right-only", "--cherry-pick", "origin/main...HEAD", "--branches"];
const DETACHED: &str = "(detached)";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WorkingTree {
    pub head: String,
    pub branch: String,
    pub tracked_edits: Vec<String>,
    pub untracked: Vec<String>,
    pub local_commits: Vec<String>,
    /// Git did not say: the empty lists above do not mean a clean tree.
    pub unread: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PinState {
    pub gitlink: String,
    pub origin: String,
    pub gitlink_known: bool,
    pub gitlink_on_origin: bool,
    pub behind: u64,
    pub ahead: u64,
    /// Empty while a broker holds the tree or there is no origin/main.
    pub tree: WorkingTree,
    /// Git was not run in the submodule: its path leaves the tree or its config is not inert.
    pub unverified: bool,
    /// A git call behind the fields above ran past its limit.
    pub unread: bool,
}

fn lines(text: &str) -> Vec<&str> {
    text.split('\n').map(|line| line.trim_end_matches(jstext::is_space)).filter(|line| !line.is_empty()).collect()
}

/// The path of a porcelain-v2 `1`, `2` or `u` record; a rename's original path follows a tab.
fn edited_path(record: &str) -> String {
    let skip = match record.chars().next() {
        Some('1') => 8,
        Some('2') => 9,
        _ => 10,
    };
    record.split('\t').next().unwrap_or("").split(' ').skip(skip).collect::<Vec<_>>().join(" ")
}

/// One porcelain-v2 status answers HEAD, branch, tracked edits and untracked files. `run` is the caller's git runner;
/// every call it gets carries `-C sub`. `submodules` is status's `--ignore-submodules` value, `all` or `dirty`: on the
/// command line it outranks what a `.gitmodules` asks, so status never enters a nested submodule's files.
pub fn working_tree(sub: &str, submodules: &str, run: &dyn Fn(&[&str]) -> Answer) -> WorkingTree {
    let call = |args: &[&str]| run(&[&["--no-optional-locks", "-C", sub], args].concat());
    let ignore = format!("--ignore-submodules={submodules}");
    let status = call(&["status", "--porcelain=v2", "--branch", "--untracked-files=all", &ignore]);
    let rows = lines(status.text());
    let header = |key: &str| {
        let start = format!("# {key} ");
        rows.iter().find_map(|row| row.strip_prefix(&start)).unwrap_or("").to_string()
    };
    let branch = header("branch.head");
    // The log fails where there is no origin/main, so only its silence counts.
    let log = call(&[&["log", "--oneline"], &UNLANDED_COMMITS[..]].concat());
    WorkingTree {
        head: header("branch.oid"),
        branch: if branch == DETACHED { String::new() } else { branch },
        tracked_edits: rows.iter().filter(|r| ["1 ", "2 ", "u "].iter().any(|start| r.starts_with(start))).map(|r| edited_path(r)).collect(),
        untracked: rows.iter().filter_map(|r| r.strip_prefix("? ")).map(str::to_string).collect(),
        local_commits: lines(log.text()).into_iter().map(str::to_string).collect(),
        unread: !matches!(status, Answer::Read(_)) || log == Answer::Unread,
    }
}

/// Starts up to eight gits.
pub fn read_pin_state(root: &str, sub_path: &str, held: bool, env: &Env) -> PinState {
    let linked = gitlink_of(root, sub_path, env);
    let link_unread = linked == Answer::Unread;
    let gitlink = linked.text().to_string();
    let Some(paths) = submodule_checkout(root, sub_path) else {
        return PinState { gitlink, unverified: true, unread: link_unread, ..PinState::default() };
    };
    let silent = std::cell::Cell::new(link_unread);
    let run = |args: &[&str]| {
        let answer = in_checkout(&paths, args, env);
        silent.set(silent.get() || answer == Answer::Unread);
        answer
    };
    let at = |args: &[&str]| run(&[&["--no-optional-locks"], args].concat());
    let ok = |args: &[&str]| matches!(at(args), Answer::Read(_));
    let count = |range: String| jstext::trim(at(&["rev-list", "--count", &range]).text()).parse().unwrap_or(0);

    let origin = jstext::trim(at(&["rev-parse", "--verify", "-q", &format!("{ORIGIN_MAIN}^{{commit}}")]).text()).to_string();
    let gitlink_known = !gitlink.is_empty() && ok(&["cat-file", "-e", &format!("{gitlink}^{{commit}}")]);
    let comparable = gitlink_known && !origin.is_empty();
    let gitlink_on_origin = comparable && ok(&["merge-base", "--is-ancestor", &gitlink, &origin]);
    let behind = if comparable { count(format!("{gitlink}..{origin}")) } else { 0 };
    let ahead = if comparable { count(format!("{origin}..{gitlink}")) } else { 0 };
    let tree = if held || origin.is_empty() { WorkingTree::default() } else { working_tree(&paths.work_tree, "dirty", &run) };
    let unread = silent.get() || tree.unread;
    PinState { gitlink, origin, gitlink_known, gitlink_on_origin, behind, ahead, tree, unverified: false, unread }
}
