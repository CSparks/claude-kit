//! The checkouts one writer's crate edits and cargo checks can sit in (hooks/lib/check-roots.mjs).

use kit_base::exec::git_try;
use kit_base::jspath::{self, Style};
use kit_base::{jstext, Env};

use crate::js::pattern;

const MAX_DEPTH: usize = 4;

fn same_dir(a: &str, b: &str) -> bool {
    let norm = |p: &str| p.replace('\\', "/").trim_end_matches('/').to_lowercase();
    norm(a) == norm(b)
}

/// The superproject at the top of `root`'s chain, or `root` itself.
pub fn outermost_root(root: &str, env: &Env) -> String {
    let mut top = root.to_string();
    for _ in 0..MAX_DEPTH {
        let up = git_try(&["rev-parse", "--show-superproject-working-tree"], &top, env);
        let above = if up.ok { jstext::trim(&up.out) } else { "" };
        if above.is_empty() || same_dir(above, &top) {
            break;
        }
        top = above.to_string();
    }
    top
}

/// Absolute paths of the submodules `root` declares.
pub fn submodule_paths(root: &str) -> Vec<String> {
    let Ok(bytes) = std::fs::read(jspath::join(Style::native(), &[root, ".gitmodules"])) else { return Vec::new() };
    pattern!(r"(?mR)^\s*path\s*=\s*(\S+)")
        .captures_iter(&String::from_utf8_lossy(&bytes))
        .map(|found| jspath::join(Style::native(), &[root, &found[1]]))
        .collect()
}

/// `root`, the outermost checkout and their submodules, each once.
pub fn check_trees(root: &str, env: &Env) -> Vec<String> {
    let top = outermost_root(root, env);
    let mut trees: Vec<String> = Vec::new();
    for tree in [root.to_string(), top.clone()].into_iter().chain(submodule_paths(&top)).chain(submodule_paths(root)) {
        if !trees.iter().any(|other| same_dir(other, &tree)) {
            trees.push(tree);
        }
    }
    trees
}
