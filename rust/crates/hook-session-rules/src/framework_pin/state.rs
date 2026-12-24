//! What a consumer's framework submodule looks like now, read with git only (framework-pin/state.mjs). No read
//! refreshes an index.

use kit_base::exec::{git, git_try};
use kit_base::jspath::{self, Style};
use kit_base::{jstext, Env};

use super::submodule::gitlink_of;

const ORIGIN_MAIN: &str = "origin/main";
const DETACHED: &str = "(detached)";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WorkingTree {
    pub head: String,
    pub branch: String,
    pub tracked_edits: Vec<String>,
    pub untracked: Vec<String>,
    pub local_commits: Vec<String>,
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
/// every call it gets carries `-C sub`.
pub fn working_tree(sub: &str, run: &dyn Fn(&[&str]) -> String) -> WorkingTree {
    let call = |args: &[&str]| run(&[&["--no-optional-locks", "-C", sub], args].concat());
    let status = call(&["status", "--porcelain=v2", "--branch", "--untracked-files=all"]);
    let rows = lines(&status);
    let header = |key: &str| {
        let start = format!("# {key} ");
        rows.iter().find_map(|row| row.strip_prefix(&start)).unwrap_or("").to_string()
    };
    let branch = header("branch.head");
    WorkingTree {
        head: header("branch.oid"),
        branch: if branch == DETACHED { String::new() } else { branch },
        tracked_edits: rows.iter().filter(|r| ["1 ", "2 ", "u "].iter().any(|start| r.starts_with(start))).map(|r| edited_path(r)).collect(),
        untracked: rows.iter().filter_map(|r| r.strip_prefix("? ")).map(str::to_string).collect(),
        local_commits: lines(&call(&["log", "--oneline", "HEAD", "--branches", "--not", ORIGIN_MAIN])).into_iter().map(str::to_string).collect(),
    }
}

/// Starts up to eight gits.
pub fn read_pin_state(root: &str, sub_path: &str, held: bool, env: &Env) -> PinState {
    let sub = jspath::join(Style::native(), &[root, sub_path]);
    let run = |args: &[&str]| git(args, root, env);
    let at = |args: &[&str]| run(&[&["--no-optional-locks", "-C", &sub], args].concat());
    let ok = |args: &[&str]| git_try(&[&["--no-optional-locks", "-C", &sub], args].concat(), root, env).ok;
    let count = |range: String| jstext::trim(&at(&["rev-list", "--count", &range])).parse().unwrap_or(0);

    let gitlink = gitlink_of(root, sub_path, env);
    let origin = jstext::trim(&at(&["rev-parse", "--verify", "-q", &format!("{ORIGIN_MAIN}^{{commit}}")])).to_string();
    let gitlink_known = !gitlink.is_empty() && ok(&["cat-file", "-e", &format!("{gitlink}^{{commit}}")]);
    let comparable = gitlink_known && !origin.is_empty();
    let gitlink_on_origin = comparable && ok(&["merge-base", "--is-ancestor", &gitlink, &origin]);
    let behind = if comparable { count(format!("{gitlink}..{origin}")) } else { 0 };
    let ahead = if comparable { count(format!("{origin}..{gitlink}")) } else { 0 };
    let tree = if held || origin.is_empty() { WorkingTree::default() } else { working_tree(&sub, &run) };
    PinState { gitlink, origin, gitlink_known, gitlink_on_origin, behind, ahead, tree }
}
