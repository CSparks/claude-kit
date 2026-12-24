//! Folder roots under which the kit is inert. The roots are the registry's `excluded` list, which the caller reads.

use serde_json::Value;

use crate::jspath::{self, Style};
use crate::jstext;

/// The non-blank strings of a registry's `excluded` list.
pub fn excluded_roots(registry: &Value) -> Vec<String> {
    registry
        .get("excluded")
        .and_then(Value::as_array)
        .map(|roots| {
            roots.iter().filter_map(Value::as_str).filter(|root| !jstext::trim(root).is_empty()).map(str::to_string).collect()
        })
        .unwrap_or_default()
}

fn canon(path: &str, cwd: &str) -> String {
    let full = jspath::slashed(&jspath::resolve(Style::native(), cwd, &[path]));
    let full = full.trim_end_matches('/');
    if cfg!(windows) { full.to_lowercase() } else { full.to_string() }
}

/// The configured root that holds `path` or is it. `cwd` resolves a relative path.
pub fn excluded_root<'a>(path: &str, roots: &'a [String], cwd: &str) -> Option<&'a str> {
    if path.is_empty() {
        return None;
    }
    let target = canon(path, cwd);
    roots.iter().map(String::as_str).find(|root| {
        let root = canon(root, cwd);
        target == root || target.strip_prefix(&root).is_some_and(|rest| rest.starts_with('/'))
    })
}

/// The first excluded root among several candidate paths.
pub fn excluded_among<'a>(paths: &[Option<&str>], roots: &'a [String], cwd: &str) -> Option<&'a str> {
    paths.iter().flatten().find_map(|path| excluded_root(path, roots, cwd))
}

pub fn excluded_message(root: &str) -> String {
    format!("claude-kit is off under {root} (registry `excluded`, KIT-T447) — this tree runs its own workflow")
}

/// What a command run from inside an excluded tree says before it exits with status 2.
pub fn refusal(tool: &str, cwd: &str, roots: &[String]) -> Option<String> {
    excluded_root(cwd, roots, cwd).map(|hit| format!("{tool}: {}.\n", excluded_message(hit)))
}
