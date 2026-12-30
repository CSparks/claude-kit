//! Where this machine's build folders are looked for.

use kit_base::excluded_trees;
use kit_base::jspath::{self, Style};
use kit_base::Env;
use kit_store::registry::{read_registry, registry_path};
use serde_json::json;

use crate::guard::within;

/// The folder most of the registered projects lie in, and every project outside it.
pub fn scan_roots(env: &Env, cwd: &str) -> Vec<String> {
    let style = Style::native();
    let registry = read_registry(&registry_path(env));
    let projects: Vec<String> = registry.projects.values().filter_map(|path| path.as_str()).map(|path| jspath::resolve(style, cwd, &[path])).collect();
    let mut counts: Vec<(String, usize)> = Vec::new();
    for parent in projects.iter().map(|path| jspath::dirname(style, path)) {
        match counts.iter_mut().find(|(known, _)| *known == parent) {
            Some((_, count)) => *count += 1,
            None => counts.push((parent, 1)),
        }
    }
    counts.sort_by(|a, b| b.1.cmp(&a.1));
    let Some((root, _)) = counts.into_iter().next() else { return Vec::new() };
    let mut roots = vec![root];
    for path in projects {
        if !within(&path, &roots[0]) && !roots.contains(&path) {
            roots.push(path);
        }
    }
    roots
}

/// The trees the kit stays out of: not walked, not measured, not cleared.
pub fn excluded_roots(env: &Env) -> Vec<String> {
    excluded_trees::excluded_roots(&json!({ "excluded": read_registry(&registry_path(env)).excluded }))
}
