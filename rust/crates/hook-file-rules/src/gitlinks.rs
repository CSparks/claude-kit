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

/// Repo-relative paths of every gitlink in the index.
pub fn gitlink_paths(top: &str, env: &Env) -> Vec<String> {
    git(&["-c", "core.quotepath=off", "ls-files", "-s"], top, env)
        .split('\n')
        .filter(|line| is_gitlink(line))
        .map(|line| line.split_once('\t').map_or(line, |(_, path)| path).to_string())
        .collect()
}

/// The sha `rev`'s tree records for `path`, empty when it records none.
pub fn tree_pin(top: &str, rev: &str, path: &str, env: &Env) -> String {
    pin_field(&git(&["ls-tree", rev, "--", path], top, env), TREE_SHA_FIELD)
}

/// The sha the index records for `path`, empty when none.
pub fn staged_pin(top: &str, path: &str, env: &Env) -> String {
    pin_field(&git(&["ls-files", "-s", "--", path], top, env), INDEX_SHA_FIELD)
}

/// The checked-out submodule's HEAD, empty when it is not checked out.
pub fn worktree_pin(top: &str, path: &str, env: &Env) -> String {
    let dir = join(Style::native(), &[top, path]);
    if !Path::new(&join(Style::native(), &[&dir, ".git"])).exists() {
        return String::new();
    }
    kit_base::jstext::trim(&git(&["rev-parse", "HEAD"], &dir, env)).to_string()
}
