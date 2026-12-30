//! Which working tree a delegation lands in (hooks/dispatch-target.mjs): the `[tree: <path>]` tag when that path is a repo
//! root, else the session checkout. A path a brief merely mentions retargets nothing.

use kit_base::jspath::{self, Style};
use kit_base::local_path::is_local;
use kit_base::paths::git_root;
use kit_base::{jstext, local_files, Env};
use serde_json::Value;

use crate::js::pattern;
use crate::tickets::gate_tokens::TREE;

pub const TREE_FROM_TAG: &str = "the tree tag";
pub const TREE_FROM_SESSION: &str = "the session checkout";

pub fn is_worktree_isolation(value: &str) -> bool {
    jstext::trim(value).eq_ignore_ascii_case("worktree")
}

/// Whether a path read out of a prompt may reach the file system: judged by its text, before any file call.
pub fn is_openable(path: &str) -> bool {
    // A path rooted at one `/` stays readable on every system; `?` marks an object-manager spelling.
    let rooted = path.starts_with('/') && is_local(path, Style::Posix) && !path.starts_with("/\\") && !path.contains('?');
    rooted || is_local(path, Style::native())
}

/// The local absolute path the brief's tree tag names, "" otherwise.
pub fn tree_token(input: &Value) -> String {
    let given = |key: &str| input.get(key).filter(|v| !v.is_null());
    let prompt = given("prompt").or_else(|| given("message")).and_then(Value::as_str).unwrap_or("");
    let Some(found) = TREE.regex().and_then(|tree| tree.captures(prompt)) else { return String::new() };
    let path = pattern!(r#"^["'`]|["'`]$"#).replace_all(jstext::trim(&found[1]), "").into_owned();
    if is_openable(&path) {
        path
    } else {
        String::new()
    }
}

/// A worktree's `.git` is a file, a normal checkout's a directory: both count.
fn is_repo_root(path: &str) -> bool {
    // A tag may name the tree by a path rooted at `/` alone.
    jspath::realpath(path).is_some_and(|real| local_files::exists(&jspath::join(Style::native(), &[&real, ".git"])))
}

/// The checkout a brief declares with the tree tag when that path is a repo root, as git spells it; "" otherwise.
pub fn declared_tree_root(input: &Value, env: &Env) -> String {
    let declared = tree_token(input);
    if declared.is_empty() || !is_repo_root(&declared) {
        return String::new();
    }
    let root = git_root(&declared, env);
    if root.is_empty() {
        declared
    } else {
        root
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct DispatchTarget {
    pub root: String,
    pub source: &'static str,
}

/// The repo root the dispatched agent works in, and where that answer came from.
pub fn dispatch_target(session_root: &str, input: &Value, env: &Env) -> DispatchTarget {
    let declared = declared_tree_root(input, env);
    if declared.is_empty() {
        DispatchTarget { root: session_root.to_string(), source: TREE_FROM_SESSION }
    } else {
        DispatchTarget { root: declared, source: TREE_FROM_TAG }
    }
}

pub fn dispatch_target_root(session_root: &str, input: &Value, env: &Env) -> String {
    dispatch_target(session_root, input, env).root
}

/// Separators and case are presentation, not identity.
fn normalize_tree(path: &str) -> String {
    jstext::trim(path).replace('\\', "/").trim_end_matches('/').to_lowercase()
}

pub fn same_tree(a: &str, b: &str) -> bool {
    let left = normalize_tree(a);
    !left.is_empty() && left == normalize_tree(b)
}

/// Is this roster row a colleague in `target_root`'s checkout? A worktree-isolated agent never is; a row with no
/// `targetRoot` is counted.
pub fn row_shares_tree(row: Option<&Value>, target_root: &str) -> bool {
    let Some(row) = row.filter(|r| !r.is_null()) else { return false };
    if is_worktree_isolation(row.get("isolation").and_then(Value::as_str).unwrap_or("")) {
        return false;
    }
    match row.get("targetRoot").and_then(Value::as_str).filter(|root| !root.is_empty()) {
        Some(root) => same_tree(root, target_root),
        None => true,
    }
}
