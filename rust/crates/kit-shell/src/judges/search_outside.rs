//! What the path operands of a search resolve to, for the retrieval gate (hooks/lib/search-outside.mjs). A search of a
//! file outside every adopted repo is no search of the source tree.

use std::sync::LazyLock;

use kit_base::jspath::{is_absolute, join, resolve, Style};
use kit_base::paths::{adopted, git_root, git_root_of_file};
use kit_base::Env;
use kit_store::registry::{read_registry, registry_path};
use regex::Regex;
use serde_json::Value;

use crate::inert::shell_variables::{expand_variables, preceding_values};
use crate::lands_outside_repo::{lands_outside_repo, real_path};
use crate::shell_cwd::is_directory;
use crate::shell_segments::{to_path, Segments};

use super::pattern;
use super::under::rest_under;

static VARIABLE: LazyLock<Regex> = LazyLock::new(|| pattern(r"\$\{?[A-Za-z_]"));
static AI_SEGMENT: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?:^|[\\/])\.ai(?:[\\/]|$)"));

/// Each segment's text, in order, with the variables expanded that a bare `NAME=value` fixes before it. It is for
/// judging what a command names, so a loop or a sourced file in between does not unfix a literal.
pub fn resolved_segments(parts: &Segments, shell: &str) -> Vec<String> {
    let values = preceding_values(parts, shell);
    parts.parts.iter().enumerate().map(|(at, seg)| expand_variables(&seg.text, values.get(at), shell)).collect()
}

/// Every root a search must not wander into.
fn protected_roots(root: &str, cwd: &str, env: &Env) -> Vec<String> {
    let registry = read_registry(&registry_path(env));
    let here = git_root(cwd, env);
    let projects = registry.projects.values().filter_map(Value::as_str);
    projects
        .chain(registry.data_root())
        .chain(registry.unbounded())
        .chain([root, here.as_str()])
        .filter(|r| !kit_base::jstext::trim(r).is_empty())
        .map(|r| real_path(cwd, r))
        .collect()
}

/// An absolute directory inside no protected root, containing none, inside no adopted repo and under no `.ai`.
fn directory_outside_projects(native: &str, root: &str, cwd: &str, env: &Env) -> bool {
    let style = Style::native();
    let dir = real_path(cwd, &resolve(style, cwd, &[native]));
    if !is_directory(&dir) || AI_SEGMENT.is_match(&dir) || adopted(&git_root_of_file(&join(style, &[&dir, "x"]), env)) {
        return false;
    }
    protected_roots(root, cwd, env).iter().all(|p| rest_under(p, &dir).is_none() && rest_under(&dir, p).is_none())
}

fn outside_every_repo(path: &str, root: &str, cwd: &str, env: &Env) -> bool {
    let style = Style::native();
    let native = to_path(path, env);
    if !is_absolute(style, &native) || VARIABLE.is_match(&native) {
        return false;
    }
    let full = resolve(style, cwd, &[&native]);
    if is_directory(&full) {
        return directory_outside_projects(&native, root, cwd, env);
    }
    lands_outside_repo(&native, root, cwd, env) && !adopted(&git_root_of_file(&full, env))
}

/// At least one path, and every path outside every repo.
pub fn targets_outside_repos<S: AsRef<str>>(paths: &[S], root: &str, cwd: &str, env: &Env) -> bool {
    !paths.is_empty() && paths.iter().all(|p| outside_every_repo(p.as_ref(), root, cwd, env))
}

/// The block-text line naming a path that still holds a variable.
pub fn unresolved_target_note<S: AsRef<str>>(paths: &[S]) -> String {
    paths.iter().map(AsRef::as_ref).find(|p| VARIABLE.is_match(p)).map_or_else(String::new, |variable| {
        format!("\nThe search target {variable} is a shell variable this gate could not resolve. Assign it as one literal at the start of the command, before any && or || (S=/path/to/log.txt; rg <pattern> $S), or write the path out; a file outside every adopted repo then passes.\n")
    })
}
