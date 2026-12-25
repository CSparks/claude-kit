//! The submodule pointers of a superproject (hooks/lib/gitlinks.mjs), read from git, never from `.gitmodules` alone.
//! Each function starts git once.

use std::path::Path;

use kit_base::exec::git;
use kit_base::jspath::{join, Style};
use kit_base::Env;

use crate::pattern::lazy;

const GITLINK_MODE: &str = "160000";
const INDEX_SHA_FIELD: usize = 1;
const TREE_SHA_FIELD: usize = 2;

fn is_gitlink(line: &str) -> bool {
    line.strip_prefix(GITLINK_MODE).is_some_and(|rest| rest.starts_with(' '))
}

/// The field of the first output line when it is a gitlink, else empty.
fn pin_field(out: &str, field: usize) -> String {
    let entry = out.split('\n').find(|line| !line.is_empty()).unwrap_or("");
    if !is_gitlink(entry) {
        return String::new();
    }
    lazy!(r"{S}+").split(entry).nth(field).unwrap_or("").to_string()
}

/// Runs git in a folder and gives its output, empty when it failed.
pub type Ask<'a> = &'a dyn Fn(&str, &[&str]) -> String;

/// Repo-relative paths of every gitlink in the index.
pub fn gitlink_paths(top: &str, env: &Env) -> Vec<String> {
    gitlink_paths_by(top, &|dir, args| git(args, dir, env))
}

/// [`gitlink_paths`] by a caller's own git, which can keep that it failed. The same holds for the other `_by`.
pub fn gitlink_paths_by(top: &str, ask: Ask) -> Vec<String> {
    ask(top, &["-c", "core.quotepath=off", "ls-files", "-s"])
        .split('\n')
        .filter(|line| is_gitlink(line))
        .map(|line| line.split_once('\t').map_or(line, |(_, path)| path).to_string())
        .collect()
}

/// The sha `rev`'s tree records for `path`, empty when it records none.
pub fn tree_pin(top: &str, rev: &str, path: &str, env: &Env) -> String {
    tree_pin_by(top, rev, path, &|dir, args| git(args, dir, env))
}

pub fn tree_pin_by(top: &str, rev: &str, path: &str, ask: Ask) -> String {
    pin_field(&ask(top, &["ls-tree", rev, "--", path]), TREE_SHA_FIELD)
}

/// The sha the index records for `path`, empty when none.
pub fn staged_pin(top: &str, path: &str, env: &Env) -> String {
    staged_pin_by(top, path, &|dir, args| git(args, dir, env))
}

pub fn staged_pin_by(top: &str, path: &str, ask: Ask) -> String {
    pin_field(&ask(top, &["ls-files", "-s", "--", path]), INDEX_SHA_FIELD)
}

/// The checked-out submodule's HEAD, empty when it is not checked out.
pub fn worktree_pin(top: &str, path: &str, env: &Env) -> String {
    worktree_pin_by(top, path, &|dir, args| git(args, dir, env))
}

pub fn worktree_pin_by(top: &str, path: &str, ask: Ask) -> String {
    let dir = join(Style::native(), &[top, path]);
    if !Path::new(&join(Style::native(), &[&dir, ".git"])).exists() {
        return String::new();
    }
    kit_base::jstext::trim(&ask(&dir, &["rev-parse", "HEAD"])).to_string()
}
