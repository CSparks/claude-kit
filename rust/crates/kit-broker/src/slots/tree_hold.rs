//! A shell command that rewrites a work tree (`git pull`, `cargo fmt`) holds no one file: it waits for every build that
//! compiles anything of the tree, and marks the tree while it runs (KIT-D240). A record of a tree, a mark or an edit window,
//! carries `tree` and says whether the command writes the repos below it too.

use std::io;

use kit_base::jspath::{self, Style};
use kit_base::{paths, Env};
use serde_json::Value;

use super::build_slot_dir::{queue_dir, slot_dir};
use super::build_slot_store::{alive, live_holds, names_in, read_rec};
use super::build_write_hold::{is_other_writer, is_unreadable, stamp, HoldContext, TESTING_PHASE};
use super::cargo_scope_dirs::{in_scope, NOT_COMPILED_MARK};

/// The fields of a record that stands for a whole tree.
pub const TREE: &str = "tree";
pub const RECURSIVE: &str = "recursive";

/// A work tree a command writes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tree {
    pub root: String,
    /// The command writes its submodules too.
    pub recursive: bool,
}

fn slash(path: &str) -> String {
    path.replace('\\', "/").trim_end_matches('/').to_lowercase()
}

fn under(path: &str, folder: &str) -> bool {
    path.strip_prefix(folder).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// The work tree `path`, a file or a folder, belongs to.
fn repo_of(path: &str, env: &Env) -> String {
    let root = if kit_base::local_files::is_dir(path) { paths::git_root(path, env) } else { paths::git_root_of_file(path, env) };
    slash(&root)
}

/// Whether a build of `scope` compiles anything `tree` writes: a held path of the tree's own repo, or one the tree lies in.
/// A submodule's files are the tree's only for a command that writes them.
pub fn is_compiled(tree: &Tree, scope: &[&str], env: &Env) -> bool {
    let root = slash(&tree.root);
    scope.iter().filter(|held| !held.starts_with(NOT_COMPILED_MARK)).any(|held| {
        let entry = slash(held);
        under(&root, &entry) || (under(&entry, &root) && (tree.recursive || repo_of(held, env) == root))
    })
}

/// Whether the mark or edit window `record` is of something a build of `scope` reads.
pub(super) fn covered(record: &Value, scope: &[&str], env: &Env) -> bool {
    let file = record.get("file").and_then(Value::as_str).unwrap_or("");
    if record.get(TREE).and_then(Value::as_bool) != Some(true) {
        return in_scope(file, scope);
    }
    let recursive = record.get(RECURSIVE).and_then(Value::as_bool) == Some(true);
    is_compiled(&Tree { root: file.to_string(), recursive }, scope, env)
}

fn holds_tree(record: &Value, trees: &[Tree], env: &Env) -> bool {
    if is_unreadable(record) {
        return true;
    }
    if record.get("phase").and_then(Value::as_str) == Some(TESTING_PHASE) {
        return false;
    }
    let Some(scope) = record.get("scope").and_then(Value::as_array) else { return false };
    let scope: Vec<&str> = scope.iter().filter_map(Value::as_str).collect();
    trees.iter().any(|tree| is_compiled(tree, &scope, env))
}

/// A live hold whose build compiles something of one of `trees`, whoever started it.
pub fn compiling_trees(trees: &[Tree], at: HoldContext) -> io::Result<Option<Value>> {
    Ok(live_holds(&slot_dir(at.env), at.now_ms)?.into_iter().find(|hold| holds_tree(hold, trees, at.env)))
}

/// Whether a queued build that asked before `asked_ms` compiles something of `trees` and is not `writer`'s.
pub fn is_queued_ahead_of_trees(trees: &[Tree], writer: &str, asked_ms: i64, at: HoldContext) -> io::Result<bool> {
    let queue = queue_dir(&slot_dir(at.env));
    if !std::path::Path::new(&queue).is_dir() {
        return Ok(false);
    }
    Ok(names_in(&queue)?.into_iter().any(|name| {
        read_rec(&jspath::join(Style::native(), &[&queue, &name])).is_some_and(|ticket| {
            alive(Some(&ticket)) && is_other_writer(&ticket, writer) && stamp(ticket.get("ts")).is_some_and(|ts| ts < asked_ms) && holds_tree(&ticket, trees, at.env)
        })
    }))
}
